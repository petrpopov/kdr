//! Каталог ВСЕХ настроек порта: что за ключ, где его читает оригинал, применяет ли его порт.
//!
//! Один источник правды для интерфейса `Options` и для документа `docs/options-keys.md` (его пишет
//! [`render_markdown`], тест `catalog_doc_is_in_sync` следит за совпадением). Набор ключей — реестр
//! `kdgame.exe` (`sub_4908A0`, 56 ключей) плюс то, что знает только `Options.exe` (таких нет: его 34
//! ключа — подмножество реестра, см. `docs/archive/audit/recon-options-exe-keys.md`).
//!
//! Откуда сведения:
//! * умолчание, тип — `sub_4908A0` (реестр игры; тест `kdgame/tests/unit/config_golden.rs` сверяет каталог с
//!   `kdgame::core::config::DEFAULTS` построчно);
//! * «читает оригинал» — перекрёстные ссылки на строку ключа в `kdgame.exe` (рекон-корпус,
//!   `tools/recon_query.py grep`): `R` — функции-читатели (`sub_48F550`/`sub_48F3F0`), `W` — писатели
//!   экрана настроек (`sub_409xxx`/`sub_40Axxx`, `OptionsWrapper::Apply`);
//! * диапазон — арифметика применителей экрана настроек игры (`sub_409D70`: `p·4.5+0.5` и т. д., см.
//!   `kdgame::logic::ui::options::to_config`), для ключей, которых в игре на экране нет — диалог
//!   `Options.exe` (`pages.cpp`);
//! * «порт применяет» — grep по `crates/kdgame` (кто читает ключ и что с ним делает).
use std::fmt::Write as _;

/// Тип значения и допустимые границы (поле формы `Options`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Флажок; в файле `0`/`1`.
    Bool,
    /// Целое в `[min, max]`.
    Int { min: i64, max: i64 },
    /// Дробное в `[min, max]`; в файле шесть знаков после точки (`%f`).
    Float { min: f32, max: f32 },
    /// Выбор из списка; в файле номер пункта.
    Choice(&'static [&'static str]),
    /// Строка.
    Text,
}

/// Умолчание реестра игры (`sub_4908A0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Def {
    Int(i64),
    Float(f32),
    Text(&'static str),
}

/// Значение настройки в памяти.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f32),
    Text(String),
}

impl From<Def> for Value {
    fn from(def: Def) -> Self {
        match def {
            Def::Int(v) => Value::Int(v),
            Def::Float(v) => Value::Float(v),
            Def::Text(v) => Value::Text(v.to_owned()),
        }
    }
}

/// Группа в окне `Options` (порядок — порядок вкладок).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Video,
    Sound,
    Input,
    Gameplay,
    Camera,
    Interface,
    /// Диагностика: группа пуста (отладка и журнал переехали на вкладку YOLO), своей вкладки нет.
    Diagnostics,
    /// YOLO: всё, что порт добавил помимо оригинальных опций (вид меню и загрузки, звук, отладка, журнал, консоль); затеи «по фану» (`port.yolo.*`) работают только при общем выключателе `port.yolo.enabled`.
    Yolo,
    /// Устаревшее и служебное: видно только при «Показать все опции».
    Legacy,
}

/// Раздел вкладки YOLO, в котором показывается ключ (порядок разделов — [`YOLO_SECTIONS`]).
#[must_use]
pub fn yolo_section(key: &str) -> &'static str {
    match key {
        "port.menu.blur_background"
        | "port.menu.blur_brightness"
        | "port.menu.native_size"
        | "port.loading.blur_background"
        | "port.loading.native_size" => "Вид",
        "port.sound.hover_fallback" => "Звук",
        "port.debug.enabled" | "port.log.enabled" => "Отладка и журнал",
        "port.console.enabled" => "Консоль",
        "port.yolo.pathfinding"
        | "port.yolo.run_accuracy_penalty"
        | "port.yolo.concurrent_orders"
        | "port.yolo.script_doors_no_wait"
        | "port.yolo.door_speed"
        | "port.yolo.stray_kills_no_grudge"
        | "port.yolo.squad_group"
        | "port.yolo.peace_hide_move_cost"
        | "port.yolo.hide_ai_brawl"
        | "port.yolo.close_open_doors"
        | "port.yolo.board_trams" => "Тактика",
        _ => "Затеи YOLO",
    }
}

/// Зависимость контролов: пока включён ключ `.0`, ключ `key` недоступен для правки (серый), причина — `.1`. Движок при этом тоже игнорирует `key`.
#[must_use]
pub fn inactive_while(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        "port.yolo.music_no_heavy" => Some((
            "port.yolo.music_peace_only",
            "Недоступно: включена «Всегда мирная музыка».",
        )),
        _ => None,
    }
}

/// Обратная зависимость: ключ `key` правится, только пока включён ключ `.0` (иначе серый, причина — `.1`).
#[must_use]
pub fn active_only_with(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        "port.yolo.map_banner_seconds" => Some((
            "port.yolo.map_banner",
            "Недоступно: выключена «Надпись „Карта загружена“».",
        )),
        _ => None,
    }
}

/// Разделы вкладки YOLO по порядку; последний («Затеи YOLO») серый, пока погашен `port.yolo.enabled`.
pub const YOLO_SECTIONS: [&str; 6] = [
    "Вид",
    "Звук",
    "Отладка и журнал",
    "Консоль",
    "Тактика",
    "Затеи YOLO",
];

/// Разделы вкладки YOLO, привязанные к `port.yolo.enabled` (серые при выключенном YOLO): «Затеи YOLO» и «Тактика».
#[must_use]
pub fn yolo_section_is_gated(section: &str) -> bool {
    matches!(section, "Тактика" | "Затеи YOLO")
}

impl Group {
    /// Группы, у которых есть собственная вкладка (все, кроме [`Group::Legacy`] и пустой [`Group::Diagnostics`]).
    pub const TABS: [Group; 7] = [
        Group::Video,
        Group::Sound,
        Group::Input,
        Group::Gameplay,
        Group::Camera,
        Group::Interface,
        Group::Yolo,
    ];

    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Group::Video => "Видео",
            Group::Sound => "Звук",
            Group::Input => "Управление",
            Group::Gameplay => "Игровой процесс",
            Group::Camera => "Камера",
            Group::Interface => "Интерфейс",
            Group::Diagnostics => "Диагностика",
            Group::Yolo => "YOLO",
            Group::Legacy => "Устаревшее и служебное",
        }
    }
}

/// Кому показывать.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Основные: видны всегда.
    Basic,
    /// Редкие и тонкие: только при «Показать все опции».
    Advanced,
}

/// Откуда опция.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Ключ реестра оригинала (`sub_4908A0`).
    Original,
    /// Добавлено портом (в `system.cfg` таких ключей нет: оригинал-писатель не знает чужих ключей).
    Port,
}

/// Что делает с ключом порт.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Порт читает ключ и применяет.
    Applied,
    /// Оригинал ключ применяет, порт пока нет: задача (см. поле `note`).
    NotApplied,
    /// Ключ ничего не меняет: оригинал не читает его на уровне (или не читает вовсе).
    NoEffect,
    /// Устарело: видеодрайвер/устройство DirectDraw/Direct3D 7 и т. п., в порте это не нужно.
    Obsolete,
}

impl Status {
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Status::Applied => "применяется",
            Status::NotApplied => "пока не применяется (задача)",
            Status::NoEffect => "ни на что не влияет",
            Status::Obsolete => "устарело, исключено",
        }
    }
}

/// Описание одной настройки.
#[derive(Clone, Copy, Debug)]
pub struct OptionDef {
    pub key: &'static str,
    pub group: Group,
    pub level: Level,
    pub kind: Kind,
    pub default: Def,
    pub label: &'static str,
    pub hint: &'static str,
    /// Где читает оригинал (функции `kdgame.exe`), пусто — нигде.
    pub read_at: &'static str,
    pub origin: Origin,
    pub status: Status,
    /// Почему не применяется/исключено, либо уточнение.
    pub note: &'static str,
}

const DIFFICULTY: &[&str] = &[
    "Розовый мир (наилегчайший)",
    "Жизнь в раю (легкий)",
    "Реальность (нормальный)",
    "Герои умирают первыми (тяжелый)",
];

#[allow(clippy::too_many_arguments)]
const fn o(
    key: &'static str,
    group: Group,
    level: Level,
    kind: Kind,
    default: Def,
    label: &'static str,
    hint: &'static str,
    read_at: &'static str,
    status: Status,
    note: &'static str,
) -> OptionDef {
    OptionDef {
        key,
        group,
        level,
        kind,
        default,
        label,
        hint,
        read_at,
        origin: Origin::Original,
        status,
        note,
    }
}

/// Ключ ПОРТА (у оригинала его нет, {ОТСТ} решение владельца): тот же [`OptionDef`], `read_at` пуст, источник [`Origin::Port`], порт его применяет.
#[allow(clippy::too_many_arguments)]
const fn p(
    key: &'static str,
    group: Group,
    level: Level,
    kind: Kind,
    default: Def,
    label: &'static str,
    hint: &'static str,
    note: &'static str,
) -> OptionDef {
    OptionDef {
        key,
        group,
        level,
        kind,
        default,
        label,
        hint,
        read_at: "",
        origin: Origin::Port,
        status: Status::Applied,
        note,
    }
}

const WINDOW_MODES: &[&str] = &[
    "Окно",
    "Без рамки (на весь экран)",
    "Эксклюзивный (на весь экран)",
];

const PATHFINDING_MODES: &[&str] = &["Как в оригинале", "A*", "Меньше поворотов (прямые пути)"];

const UI_SCALE_MODES: &[&str] = &["Авто", "×1", "×2", "×3", "×4", "Как в системе"];

use Def as D;
use Group as G;
use Kind as K;
use Level::{Advanced, Basic};
use Status::{Applied, NotApplied};

/// Все настройки, по алфавиту ключей (как их пишет `sub_48F120`).
pub const OPTIONS: &[OptionDef] = &[
    o("game.animaquality", G::Video, Basic, K::Float { min: 0.0, max: 1.0 }, D::Float(1.0),
        "Качество анимации", "Чем выше, тем ровнее персонажи поворачиваются на месте.",
        "R: sub_441F00, sub_4423B0; читатель поля: sub_44AF50", Applied,
        "Разброс метки времени обновления тела: dt поворота на месте = кадр − (r−0.5)/(62·q). Анимация и ходьба идут по истинному времени."),
    o("game.anispeed", G::Gameplay, Basic, K::Float { min: 0.5, max: 5.0 }, D::Float(1.5),
        "Скорость анимации", "Скорость движений и ходьбы персонажей; в оригинале 1.5.",
        "R: sub_441F00, sub_4423B0, sub_47FED0; W: sub_409D70", Applied, ""),
    o("game.camera_speed", G::Camera, Basic, K::Float { min: 0.5, max: 5.0 }, D::Float(1.5),
        "Скорость камеры", "Как быстро едет камера.",
        "R: sub_402CF0, sub_47FED0; W: sub_409DD0", Applied, ""),
    o("game.dynamic_lights", G::Gameplay, Advanced, K::Bool, D::Int(1),
        "Динамическое освещение", "Тающие вспышки от выстрелов и взрывов, плавное появление следов.",
        "R: sub_41EF70, sub_47FFE0, sub_414F30; W: sub_409E70", Applied,
        "Настоящих ламп у оригинала нет (SetLight не вызывается): «динамический свет» — декали dynlight/flash_dynlight (смешивание one one) с временем жизни. Флаг пишется в уровень (sub_41EF70, поле +2268); читает его покадровое обновление декалей sub_414F30: у dmark и blood включает перекраску вершин и спад по SwitchTime; у splash линейный спад идёт всегда. Порт читает флаг при создании декали (particles/factory.rs). Проекции декалей на геометрию (sub_424360) у порта нет — это отдельная задача."),
    o("game.environment", G::Gameplay, Basic, K::Bool, D::Int(1),
        "Фон на локациях", "Небо и дали за краем карты.",
        "R: sub_4133C0, sub_47FFE0; W: sub_409F70", Applied, ""),
    o("game.helper", G::Gameplay, Basic, K::Bool, D::Int(1),
        "Подсказки помощника", "Окна-подсказки для новичка. Есть только в КДР 1.8.",
        "R: sub_509150; W: sub_4D4000, sub_5AB340", Applied,
        "Живой только у доремастера (`game.exe`): sub_509150 читает его перед каждым показом, sub_4D4000 пишет 1 при новой игре. В `kdgame.exe` 1.64 ключ читает лишь мёртвый код помощника (sub_522910(8) из sub_52FA00) и пишет новая игра (sub_47A1F0): менеджера помощников в образе нет (docs/spec-b3a-helper.md)."),
    o("game.hidden_movement.civilian_humans_traders.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: гражданские и торговцы", "",
        "R: sub_47FDB0; W: sub_409E50", Applied, ""),
    o("game.hidden_movement.civilian_humans_traders.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: гражданские и торговцы", "",
        "R: sub_47FDB0; W: sub_409E30", Applied, ""),
    o("game.hidden_movement.civilian_vehicles.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: гражданская техника", "",
        "R: sub_47FDB0; W: sub_40A280", Applied, ""),
    o("game.hidden_movement.civilian_vehicles.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: гражданская техника", "",
        "R: sub_47FDB0; W: sub_40A260", Applied, ""),
    o("game.hidden_movement.enemy_related.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: враги", "Эта же галка решает и показ выстрелов врагов (так в оригинале).",
        "R: sub_47FDB0, sub_50DC20; W: sub_409F50", Applied,
        "Камеру хода ИИ строит sub_50DC20 по таблице ключей off_7035F8, где индексы 9 и 10 указывают на ОДИН ключ — этот: он зажигает и бит хода, и бит выстрела врагов."),
    o("game.hidden_movement.enemy_related.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: враги", "Ничего не меняет: выстрелы врагов следуют галке «Следить за движением: враги» (так в оригинале).",
        "R: sub_47FDB0; W: sub_409F30", Applied,
        "Ошибка оригинала, порт её повторяет: таблица ключей off_7035F8 на месте этого ключа повторяет указатель на enemy_related.move, так что ключ читает только вкладка настроек (sub_47FDB0), камера хода ИИ (sub_50DC20) — нет."),
    o("game.hidden_movement.friend_related.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: союзники", "",
        "R: sub_47FDB0; W: sub_409D10", Applied, ""),
    o("game.hidden_movement.friend_related.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: союзники", "",
        "R: sub_47FDB0; W: sub_409CF0", Applied, ""),
    o("game.hidden_movement.neutral_related.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: нейтральные", "",
        "R: sub_47FDB0; W: sub_40A140", Applied, ""),
    o("game.hidden_movement.neutral_related.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: нейтральные", "",
        "R: sub_47FDB0; W: sub_40A120", Applied, ""),
    o("game.mark_path", G::Interface, Basic, K::Bool, D::Int(1),
        "Показывать путь перемещения", "Подсветка маршрута идущего бойца.",
        "R: sub_409070; W: sub_40A200", Applied, ""),
    o("game.mark_wave_front", G::Interface, Basic, K::Bool, D::Int(1),
        "Показывать доступную область перемещений", "Клетки, до которых боец дойдёт за ход.",
        "R: sub_408EE0; W: sub_40A000", Applied, ""),
    o("game.marks_on_walls", G::Gameplay, Advanced, K::Bool, D::Int(1),
        "Следы на стенах", "Следы пуль и взрывов, пятна крови.",
        "R: sub_41EF70, sub_47FFE0; W: sub_40A040", Applied,
        "Оригинал кладёт флаг в уровень (sub_41EF70, поле +2269): без него метка не проецируется на геометрию (sub_41DA60). Порт при выключенном флаге не строит декали MarkEffect (следы от пуль, взрывов, кровь). Вывод по коду, живой замер не делался."),
    o("game.mod", G::Legacy, Advanced, K::Text, D::Text(""),
        "Модификация", "Выбирается на вкладке «Модификации».",
        "R: sub_477CF0, sub_4AEE60", Applied, ""),
    o("game.movies", G::Legacy, Advanced, K::Int { min: 0, max: i64::MAX }, D::Int(0),
        "Просмотренные ролики (маска)", "Служебное: какие ролики уже просмотрены.",
        "R: sub_40C790, sub_40C880", Applied, "Не для ручной правки."),
    o("game.sound.ambientvol", G::Sound, Basic, K::Int { min: 0, max: 100 }, D::Int(50),
        "Громкость окружения", "Фоновые звуки уровня.",
        "R: sub_402650, sub_47FCD0, sub_480520; W: sub_409D30", Applied, ""),
    o("game.sound.effectsvol", G::Sound, Basic, K::Int { min: 0, max: 100 }, D::Int(50),
        "Громкость эффектов", "Выстрелы, взрывы, шаги.",
        "R: sub_402650, sub_47FCD0, sub_480660; W: sub_409EF0", Applied, ""),
    o("game.sound.musicvol", G::Sound, Basic, K::Int { min: 0, max: 100 }, D::Int(50),
        "Громкость музыки", "Музыкальные темы.",
        "R: sub_402650, sub_47FCD0, sub_480C50; W: sub_40A0E0", Applied, ""),
    o("game.sound.voicesvol", G::Sound, Basic, K::Int { min: 0, max: 100 }, D::Int(50),
        "Громкость голосов", "Реплики персонажей.",
        "R: sub_402650, sub_47FCD0; W: sub_40A2A0", Applied, ""),
    o("game.type", G::Gameplay, Basic, K::Choice(DIFFICULTY), D::Int(2),
        "Сложность игры", "Действует с новой игры.",
        "R: sub_50E530, sub_54AE70", Applied, ""),
    p("port.console.enabled", G::Yolo, Basic, K::Bool, D::Int(0),
        "Консоль на тильде", "Консоль на клавише ~ без режима разработчика: только безопасные команды. Читы — только в режиме разработчика.",
        "Ключ порта: у оригинала консоли нет."),
    p("port.debug.enabled", G::Yolo, Basic, K::Bool, D::Int(0),
        "Режим разработчика", "Отладочные клавиши в игре: читы, консоль, снимок сцены, осмотр клетки. Игроку не нужен.",
        "Ключ порта: у оригинала отладочных клавиш нет."),
    p("port.loading.blur_background", G::Yolo, Basic, K::Bool, D::Int(0),
        "Размытый фон экрана загрузки", "Поля вокруг картинки загрузки — её размытая копия, а не чёрные.",
        "Ключ порта: у оригинала экрана 800×600 в окне нет."),
    p("port.loading.native_size", G::Yolo, Basic, K::Bool, D::Int(1),
        "Экран загрузки в родном размере", "Картинка загрузки 1:1 по центру, без увеличения.",
        "Ключ порта: у оригинала экрана 800×600 в окне нет."),
    p("port.log.enabled", G::Yolo, Basic, K::Bool, D::Int(1),
        "Записывать лог запуска", "Каждый запуск пишет файл в папку kdrport_logs рядом с игрой. При ошибке пришлите эту папку.",
        "Ключ порта: у оригинала лога в файл нет."),
    p("port.menu.blur_background", G::Yolo, Basic, K::Bool, D::Int(1),
        "Размытый фон меню", "Поля вокруг меню — его размытая копия, а не чёрные.",
        "Ключ порта: у оригинала полей нет (экран 800×600)."),
    p("port.menu.blur_brightness", G::Yolo, Basic, K::Int { min: 20, max: 100 }, D::Int(60),
        "Яркость размытого фона", "Яркость размытых полей у меню и загрузки: 100 — без затемнения.",
        "Ключ порта: у оригинала полей нет."),
    p("port.menu.native_size", G::Yolo, Basic, K::Bool, D::Int(0),
        "Главное меню в родном размере", "Меню 1:1 по центру, без увеличения.",
        "Ключ порта: у оригинала окно всегда 800×600 и меню 1:1."),
    p("port.overlay.fps_shown", G::Legacy, Advanced, K::Bool, D::Int(0),
        "Счётчик кадров показан", "Служебное: показан ли счётчик кадров. Переключается клавишей «Счётчик кадров» (U).",
        "Ключ порта: помнит состояние клавиши fps_overlay между запусками. Действует при port.yolo.fps_counter."),
    p("port.overlay.stats_shown", G::Legacy, Advanced, K::Bool, D::Int(0),
        "Статистика игры показана", "Служебное: показана ли статистика игры. Переключается клавишей «Статистика игры» (P).",
        "Ключ порта: помнит состояние клавиши stats_overlay между запусками. Действует при port.yolo.game_stats."),
    p("port.sound.hover_fallback", G::Yolo, Basic, K::Bool, D::Int(0),
        "Звук при наведении на кнопки", "Кнопки без своего звука наведения щёлкают, как кнопки журнала.",
        "Ключ порта: у оригинала в окне настроек наведение молчит (слот button_sound_selected пуст)."),
    p("port.ui.scale", G::Interface, Basic, K::Choice(UI_SCALE_MODES), D::Int(0),
        "Масштаб интерфейса в уровне", "Во сколько раз увеличить панели и окна на карте. «Авто»: ×1 до Full HD, ×2 на 4K. Главное меню подстраивается под окно само.",
        "Ключ порта: у оригинала фиксированный интерфейс 640×480. Режимы: авто, ×1…×4, как в ОС."),
    p("port.window.height", G::Video, Basic, K::Int { min: 600, max: 4320 }, D::Int(0),
        "Высота", "Меньше картинка — быстрее игра. Настройка общая для всех игр.",
        "Ключ порта: у оригинала размера окна нет, рендер закреплён на 800×600. Заменяет system.video.height (1024×768, которое никто не читал). 0 — по экрану (умолчание; прежнее умолчание 1600×1200 переносится как «по экрану»). Хранится в общем файле порта port.cfg."),
    p("port.window.maximized", G::Video, Advanced, K::Bool, D::Int(0),
        "Открывать окно развёрнутым", "Окно сразу на весь рабочий стол, с рамкой.",
        "Ключ порта."),
    p("port.window.mode", G::Video, Basic, K::Choice(WINDOW_MODES), D::Int(0),
        "Режим окна", "«Без рамки» — на весь экран без смены режима монитора (рекомендуется). «Эксклюзивный» переключает монитор на заданный размер, если монитор его умеет.",
        "Ключ порта: заменяет system.video.windowed (значение переносится при первом чтении)."),
    p("port.window.remember_size", G::Video, Advanced, K::Bool, D::Int(1),
        "Запоминать размер окна", "Размер окна, растянутого мышью, запоминается при выходе.",
        "Ключ порта."),
    p("port.window.width", G::Video, Basic, K::Int { min: 800, max: 7680 }, D::Int(0),
        "Ширина", "В окне — размер окна; на весь экран — размер картинки, растянутой до экрана.",
        "Ключ порта: заменяет system.video.width. 0 — по экрану (умолчание). Хранится в общем файле порта port.cfg."),
    p("port.yolo.auto_sort", G::Yolo, Basic, K::Bool, D::Int(0),
        "Автосортировка рюкзака", "Предмет с земли или от торговца укладывает рюкзак плотнее и склеивает одинаковые обоймы. Его можно положить и туда, где без перекладки места нет: отказ — только если не уложить никак. Перекладка вещей внутри инвентаря рюкзак не сортирует.",
        "Ключ порта: у оригинала раскладка — первое свободное место в порядке слотов (SlotStrategy::Fill sub_5B2190, сброс sub_5B1BE0/sub_486600), не влезло — отказ aiu_pack_is_full; склейка только сбросом пачки на пачку (sub_5B2F50). Порт переписывает порядок слотов рюкзака так, чтобы та же раскладка легла плотно; склейка — по ёмкости пачки. Читает level::scene::ui::backpack_sort (logic::backpack_pack)."),
    p("port.yolo.autosave_level", G::Yolo, Basic, K::Bool, D::Int(0),
        "Автосейв при смене карты", "Перед уходом через выход карты игра сохраняется во вторую быструю строку (save1). При переходе по сюжету или приказу — сразу по прибытии, когда игрок снова может действовать.",
        "Ключ порта: у оригинала автосохранения нет. Переход по скрипту (level(X), sub_549ED0) сохраняется на новой карте: к уходу кампания уже переключена, а очередь актов в сейв не пишется. Читает level::scene::ui::autosave."),
    p("port.yolo.autosave_level_name", G::Yolo, Basic, K::Text, D::Text("Карта DD.MM HH:mm"),
        "Имя автосейва смены карты", "YYYY — год, YY — две цифры года, MM — месяц, DD — день, HH — час, mm — минуты, ss — секунды. В строке сохранения помещается 18 знаков, длиннее обрезается.",
        "Ключ порта: шаблон подписи (description) автосейва смены карты. Читает logic::saves::autosave_description."),
    p("port.yolo.autosave_turn", G::Yolo, Basic, K::Bool, D::Int(0),
        "Автосейв перед концом хода", "Перед каждым концом хода (Enter или кнопка) игра сохраняется в первую быструю строку (save0).",
        "Ключ порта: у оригинала автосохранения нет. F5 по-прежнему пишет в более старую из строк save0/save1 (sub_465200) и может перезаписать автосейв, панель сохранения тоже. Читает level::scene::ui::autosave."),
    p("port.yolo.autosave_turn_name", G::Yolo, Basic, K::Text, D::Text("Ход DD.MM HH:mm"),
        "Имя автосейва хода", "YYYY — год, YY — две цифры года, MM — месяц, DD — день, HH — час, mm — минуты, ss — секунды. В строке сохранения помещается 18 знаков, длиннее обрезается.",
        "Ключ порта: шаблон подписи (description) автосейва хода. Читает logic::saves::autosave_description."),
    p("port.yolo.big_squad", G::Yolo, Basic, K::Bool, D::Int(0),
        "Отряд больше шести", "В отряд можно набрать больше шести бойцов.",
        "Ключ порта: у оригинала предел «5 на категорию» (sub_5C64B0) и красных хексов выхода шесть."),
    p("port.yolo.board_trams", G::Yolo, Basic, K::Bool, D::Int(0),
        "Садиться в трамвай", "В трамвай и автобус, которые возит сюжет, можно сесть, как в доремастере.",
        "Ключ порта: у ремастера скриптовый трамвай city_bus_02 стоит в таблице спавна с team=enemy, spawnz применяет её (sub_54B490 → sub_549BC0, setTeam sub_51FDF0), и курсор посадки (test al,0xD @0x573542) и слот 3 посадки (sub_5804D0) вражескую технику не пускают. У доремастера посадка есть всегда. Читает level::scene::tactical::boarding (boards_as_unowned)."),
    p("port.yolo.buy_to_backpack", G::Yolo, Basic, K::Bool, D::Int(0),
        "Покупка сразу в рюкзак", "Купленное ложится не на прилавок, а сразу в рюкзак бойца, который торгует. Не помещается или боец не может это взять — ложится на прилавок, как в оригинале.",
        "Ключ порта: у оригинала кнопка buy после sub_5888C0 кладёт вещь в зону S_TRADE (sub_587A20 -> sub_587500), откуда игрок переносит её сам. Читает level::scene::ui::trade (buy_into_backpack)."),
    p("port.yolo.carry_robots", G::Yolo, Basic, K::Bool, D::Int(0),
        "Взломанные роботы едут с отрядом", "Взломанные дроны и роботы, приведённые на участок перехода, переезжают с отрядом на следующую карту.",
        "Ключ порта: у 1.64 заход на карту сносит роботов (sub_50BA00), у доремастера тоже. Читает level::scene::world::transport (logic::transport_carry)."),
    p("port.yolo.carry_transport", G::Yolo, Basic, K::Bool, D::Int(0),
        "Машина едет с отрядом", "Машина с бойцами внутри, целиком стоящая на участке перехода, переезжает с отрядом; бойцы остаются в ней.",
        "Ключ порта: у 1.64 заход на карту высаживает экипаж и сносит технику (sub_5107C0); доремастерный game.exe машину с экипажем не сносил (sub_55A360), у доремастера перенос есть и без галки. Читает level::scene::world::transport (logic::transport_carry)."),
    p("port.yolo.close_open_doors", G::Yolo, Basic, K::Bool, D::Int(0),
        "Закрывать открытые двери щелчком", "Щелчок по створке открытой двери закрывает её: боец подходит и тратит очки действия, как при открытии. Без галки над открытой створкой обычная стрелка и щелчок ничего не делает, как в оригинале.",
        "Ключ порта: у оригинала Use-проверка sub_5663A0 над открытой дверью отказывает: sub_567540 -> sub_522080 -> sub_436BC0 (use && IsClosed) ложно, двери нет в бюро sub_578040; курсор остаётся стрелкой, щелчок не доходит до sub_569380. Скрипты open()/close() и ИИ не затронуты. Читает level::scene::input::cursor (open_door_refuses_use)."),
    p("port.yolo.concurrent_orders", G::Yolo, Basic, K::Bool, D::Int(0),
        "Приказы нескольким бойцам", "Пока один боец идёт, другому можно сразу приказать идти или стрелять.",
        "Ключ порта: у оригинала ввод заперт, пока играет любая активность (sub_569F30, GameForm+0x10). Читает level::scene::tactical::concurrent_orders."),
    p("port.yolo.debug_port", G::Yolo, Basic, K::Int { min: 0, max: 65535 }, D::Int(0),
        "Отладочный порт", "Номер порта для отладки живой игры (tools/kdr_debug.py), например 7777; 0 — выключено. Действует со следующего запуска.",
        "Ключ порта: то же, что флаг -debugport N, но без режима разработчика; флаг командной строки главнее. Слушает только 127.0.0.1. Читает kdgame::core::debug_port::port_from_config."),
    p("port.yolo.disarmed_driver", G::Yolo, Basic, K::Bool, D::Int(0),
        "Безоружная техника высаживает водителя", "Танк или машина противника, расстрелявшие все патроны, высаживают водителя, а сами больше не стреляют.",
        "Ключ порта: у оригинала машина без патронов каждый ход доворачивает на цель и получает отказ выстрела (sub_5283B0 код 1, sub_5B7360 → фаза 3); водителя в машине ИИ нет. Водитель — рядовой боец подкоманды машины по таблицам спавна и ai.txt; роботы (capacity 0) не высаживают. Читает kdgame::logic::dismount."),
    p("port.yolo.door_speed", G::Yolo, Basic, K::Int { min: 100, max: 400 }, D::Int(100),
        "Скорость дверей, %", "Как быстро открываются и закрываются двери: 100 — как в оригинале, 400 — вчетверо быстрее.",
        "Ключ порта: у оригинала створка едет |Δфазы| × длину клипа двери (sub_426BD0), скрипт ждёт её столько же + 0.2 с (PoL::DoorAct 0x62FFA0). Ползунок делит время хода; лифты не трогает. Читает logic::world::doors::door_speed_percent."),
    p("port.yolo.enabled", G::Yolo, Basic, K::Bool, D::Int(0),
        "YOLO mode", "Включает разделы «Тактика» и «Затеи YOLO». Остальное на вкладке от него не зависит.",
        "Ключ порта: у оригинала таких затей нет. Проверка в коде — kdgame::core::yolo::enabled()."),
    p("port.yolo.fps_counter", G::Yolo, Basic, K::Bool, D::Int(0),
        "Счётчик кадров", "Клавиша U показывает справа, сколько кадров в секунду рисует игра.",
        "Ключ порта: у оригинала счётчика кадров нет. Клавиша — действие fps_overlay раскладки."),
    p("port.yolo.game_stats", G::Yolo, Basic, K::Bool, D::Int(0),
        "Статистика игры", "Клавиша P показывает справа, сколько врагов убил отряд за всю игру и сколько заданий выполнено.",
        "Ключ порта: у оригинала такого счёта нет. Убийство засчитывается, если убийца на стороне игрока (как опыт за убийство, sub_526770: cmp eax, 4); задание — квест, акты которого пишут журнал (addrec/eraserec). Счёт в сейве порта (kdgame::logic::game_stats)."),
    p("port.yolo.hide_ai_brawl", G::Yolo, Basic, K::Bool, D::Int(0),
        "Не показывать бой ИИ с ИИ", "В ходе противника стычки, где ваш отряд не участвует, проходят мгновенно и без камеры, даже если отряд их видит. Всё, что касается отряда, показывается как обычно.",
        "Ключ порта: у оригинала видимое отряду тело ходит в реальном времени (мувер sub_4507D0, 0x450841..0x450872), а камера следит по слотам CameramanImp (sub_52AB50/52AC50/52AD60/52AEC0). Читает level::scene::tactical::ai_brawl."),
    p("port.yolo.implant_extraction", G::Yolo, Basic, K::Bool, D::Int(0),
        "Извлечение имплантов с последствиями", "Вынутый имплант забирает свой бонус: боец до конца хода не действует и ещё три хода слабее.",
        "Ключ порта: у оригинала вынутый имплант не отнимает бонус и ничего не стоит."),
    p("port.yolo.keep_vehicles", G::Yolo, Basic, K::Bool, D::Int(0),
        "Сохранять машину", "Брошенная машина, на которой ездил отряд, ждёт на том месте, где её оставили, а не возвращается на стоянку.",
        "Ключ порта: у оригинала машина живёт одну карту, при возврате таблица расстановки ставит её заново. Читает level::scene::world::transport (logic::vehicle_memory)."),
    p("port.yolo.map_banner", G::Yolo, Basic, K::Bool, D::Int(0),
        "Надпись «Карта загружена»", "После загрузки карты вверху экрана на несколько секунд появляется надпись «Карта … загружена» в цветах игры.",
        "Ключ порта: у оригинала имя карты видно только на экране загрузки (ld_loadlevel, LevelName из levels.txt/locale2). Читает level::scene::ui::map_banner."),
    p("port.yolo.map_banner_seconds", G::Yolo, Basic, K::Int { min: 1, max: 30 }, D::Int(4),
        "Время надписи, с", "Сколько секунд держится надпись «Карта … загружена».",
        "Ключ порта: длительность надписи port.yolo.map_banner вместе с плавным появлением и угасанием. Читает level::scene::ui::map_banner."),
    p("port.yolo.modern_explosions", G::Yolo, Basic, K::Bool, D::Int(0),
        "Современные взрывы", "Взрывы рисуются иначе: дым ложится одним слоем и не заливает всё белым, края облака у пола мягкие, центр огня остаётся оранжевым.",
        "Ключ порта: у оригинала каждый спрайт дыма hit_grenade_smoke прибавляет к кадру src·(1−src) (blendfunc inv_dst_color one: движок путает имена, выходит SRCBLEND INVSRCCOLOR — sub_4F94F0, sub_4B2E00), пять спрайтов на взрыв (density*4+1, sub_4D7D00) и четыре взрыва на очередь battlemaster дают почти белое пятно; аддитивные слои (add, src_alpha one) обрезаются по каналам. Порт с галкой копит огонь в буфер Rgba16Float и сжимает яркость с сохранением оттенка, дым — суммой с мягким потолком (одно наложение на облако), спрайты гаснут у геометрии по глубине. Читает level::gpu::modern_fx."),
    p("port.yolo.music_no_heavy", G::Yolo, Basic, K::Bool, D::Int(0),
        "Не включать тяжёлую тему боя", "Самая тяжёлая тема боя не включается, вместо неё играет вторая.",
        "Ключ порта: у оригинала потолка темы нет (sub_50E110: пороги 50/100). Читает logic::audio::music."),
    p("port.yolo.music_peace_only", G::Yolo, Basic, K::Bool, D::Int(0),
        "Всегда мирная музыка", "Тема боя не включается никогда, всегда мирная музыка.",
        "Ключ порта: у оригинала такого нет (sub_50E110). Читает logic::audio::music."),
    p("port.yolo.object_labels", G::Yolo, Basic, K::Bool, D::Int(0),
        "Подписи объектов по Tab", "Пока зажат Tab, подписаны не только люди и техника, но и двери, пульты, хранилища и лифты: что это, заперто ли и какой нужен интеллект или ключ; нужные сюжету — голубым.",
        "Ключ порта: у оригинала Tab подписывает только сущности со слотом 21 = sub_443F20 (RealEntity, Person, Vehicle; обход sub_401950); двери и пульты — DynObject без этого слота. «Сюжет» — объект из sscene_obj.txt карты или из on_use(...) кампании. Читает level::scene::ui::object_labels."),
    p("port.yolo.pathfinding", G::Yolo, Basic, K::Choice(PATHFINDING_MODES), D::Int(0),
        "Поиск пути", "Другие способы дают путь той же длины, но другой формы.",
        "Ключ порта: у оригинала один способ (sub_55A080 + sub_55A720). Проверка в коде — logic::path::PathAlgo::configured()."),
    p("port.yolo.peace_hide_move_cost", G::Yolo, Basic, K::Bool, D::Int(0),
        "Без цены хода вне боя", "Вне боя курсор над клеткой не показывает, сколько очков действия стоит дойти до неё. В бою цена видна, как обычно.",
        "Ключ порта: у оригинала ходовой курсор (MoveCursorMgr::test sub_563700, визитор sub_572470) подписывает цену и вне боя, гейт sub_5C3800 лишь отключает нехватку. Читает level::scene::input::cursor_hints (move_price_line)."),
    p("port.yolo.push_ally", G::Yolo, Basic, K::Bool, D::Int(0),
        "Подвинуть союзника", "Зажмите «Подвинуть» (D) и щёлкните по союзнику рядом — он шагнёт в сторону. В бою стоит очков действия.",
        "Ключ порта: у оригинала такой возможности нет (его режим «обмен» Swap не подключён и меняет предметы, а не двигает тело)."),
    p("port.yolo.run_accuracy_penalty", G::Yolo, Basic, K::Int { min: 0, max: 300 }, D::Int(100),
        "Штраф точности за бег, %", "Насколько бег сбивает точность: 100 — как в оригинале, 0 — не сбивает.",
        "Ключ порта: множитель штрафа DecAccuracyDrv (sub_5C0720: (клеток-1) × accuracy_fall_factor из unit_inv.txt); восстановление 20 за ход (sub_530710, 0x703EF4) не меняется. Читает logic::accuracy::run_penalty_percent."),
    p("port.yolo.script_doors_no_wait", G::Yolo, Basic, K::Bool, D::Int(0),
        "Не ждать скриптовых дверей", "Дверь, которую открывает или закрывает сюжет вне сценки, едет сама, а отряд сразу слушается.",
        "Ключ порта: у оригинала PoL::DoorAct (0x62FFA0/0x630040) держит очередь актов на клип двери + 0.2 с, а пока очередь непуста, ввод игрока не читается (sub_510260). Читает level::scene::script_world (door)."),
    p("port.yolo.sort_hotkey", G::Yolo, Basic, K::Bool, D::Int(0),
        "Сортировка инвентаря клавишей", "При открытом инвентаре Ctrl+S (на Mac Cmd+S) раскладывает заново рюкзак и карманы выбранного бойца: одинаковые обоймы склеиваются, в карманы — аптечки, гранаты и патроны к оружию в руках, остальное плотно в рюкзак.",
        "Ключ порта: у оригинала сортировки нет, под открытым экраном клавиши мира мертвы (EmptyInputManager). Читает level::scene::ui::backpack_sort (sort_inventory_hotkey)."),
    p("port.yolo.squad_group", G::Yolo, Basic, K::Bool, D::Int(0),
        "Выделение отряда группой", "Ctrl+A (на Mac Cmd+A) или Shift+цифра выделяют несколько бойцов; щелчок по полу отправляет всех, каждый встаёт на свою клетку.",
        "Ключ порта: у оригинала игрок выделяет одно тело (GameForm+0x30), групповая ходьба PoL::MultiMoveActivity (sub_5ADBC0) есть только у скриптов. Читает level::scene::tactical::squad_group."),
    p("port.yolo.stray_kills_no_grudge", G::Yolo, Basic, K::Bool, D::Int(0),
        "Случайные жертвы не ссорят с фракцией", "Если отряд убил не того, в кого целился (осколками, взрывом робота или машины, пулей в прохожего на линии огня), фракция погибшего не становится врагом.",
        "Ключ порта: у оригинала любое убийство бойцом отряда члена фракции ссорит фракцию с игроком (EnemyDetector sub_575330 → sub_577D30), убийцей взрыва считается бросивший или убивший взорвавшуюся машину. С галкой ссору пишет только смерть той цели, в которую целились; сигналы сценария on_kill/on_dead не меняются. Читает level::scene::audio::death_strategies (enemy_detector_hears_a_death)."),
    p("port.yolo.undo_move", G::Yolo, Basic, K::Bool, D::Int(0),
        "Отмена хода", "Ctrl+Z возвращает бойца на место до приказа идти, пока не случилось ничего необратимого.",
        "Ключ порта: у оригинала отмены хода нет."),
    p("port.yolo.voice_command_chance", G::Yolo, Basic, K::Int { min: 0, max: 100 }, D::Int(100),
        "Реплики при команде, % от обычного", "Как часто бойцы отвечают на приказ: 100 — как в оригинале, 0 — молчат.",
        "Ключ порта: множитель шанса клетки move command / attack command (sub_445AD0). Действует при YOLO mode."),
    p("port.yolo.voice_lazy_npc_chance", G::Yolo, Basic, K::Int { min: 0, max: 100 }, D::Int(100),
        "Болтовня от безделья у NPC, % от обычного", "Как часто скучающие персонажи вне отряда говорят вслух: 100 — как в оригинале, 0 — молчат.",
        "Ключ порта: множитель шанса клетки lazy (sub_444510/sub_445AD0) для тел не стороны игрока."),
    p("port.yolo.voice_lazy_player_chance", G::Yolo, Basic, K::Int { min: 0, max: 100 }, D::Int(100),
        "Болтовня от безделья у отряда, % от обычного", "Как часто скучающие бойцы отряда говорят вслух: 100 — как в оригинале, 0 — молчат.",
        "Ключ порта: множитель шанса клетки lazy (sub_444510/sub_445AD0) для тел стороны игрока."),
    p("port.yolo.voice_miss_chance", G::Yolo, Basic, K::Int { min: 0, max: 100 }, D::Int(100),
        "Реплика после промахов, % от обычного", "Как часто боец ругается после трёх промахов подряд: 100 — как в оригинале, 0 — молчит.",
        "Ключ порта: множитель шанса клетки critical miss (sub_583B20 → sub_445AD0)."),
    p("port.yolo.voice_one_at_a_time", G::Yolo, Basic, K::Bool, D::Int(0),
        "Одна фоновая фраза за раз", "Фоновые реплики не перебивают друг друга.",
        "Ключ порта: у оригинала арбитраж только внутри банка одного тела (sub_444510)."),
    o("system.input.sensitivity", G::Input, Basic, K::Float { min: 0.5, max: 6.5 }, D::Float(1.7),
        "Чувствительность мыши", "Скорость поворота камеры мышью.",
        "R: sub_47FED0, sub_480BD0, sub_4AE070; W: sub_40A090", Applied, ""),
    o("system.sound.themes", G::Sound, Advanced, K::Bool, D::Int(1),
        "Музыкальные темы", "Выключено — музыки нет совсем.",
        "", Applied, "Порт читает ключ (level_music); у оригинала чтение не найдено перекрёстными ссылками."),
    o("system.video.effectsquality", G::Video, Basic, K::Float { min: 0.0, max: 1.0 }, D::Float(1.0),
        "Качество эффектов", "Сколько частиц у дыма, взрывов и следов.",
        "R: sub_47FFE0; W: sub_409EC0", Applied, ""),
    o("system.video.gamma", G::Video, Basic, K::Float { min: 0.5, max: 3.0 }, D::Float(0.8),
        "Гамма", "Яркость картинки.",
        "R: sub_47FFE0, sub_480740, sub_4AE070; W: sub_409FC0", Applied, ""),
    o("system.video.lightmaps", G::Video, Basic, K::Bool, D::Int(1),
        "Карты освещения", "Запечённые свет и тени на картах.",
        "R: sub_41EF70, sub_420670, sub_4B2E00", Applied, ""),
    o("system.video.reflection", G::Video, Advanced, K::Bool, D::Int(1),
        "Отражения", "Отражения на стёклах и гладких поверхностях.",
        "R: sub_4B2E00", Applied,
        "Оригинал кладёт флаг при создании материалов (sub_4B2E00), перебор проходов (sub_4B4CA0) пропускает tcGen reflection; порт отбрасывает такие проходы при сборке уровня. Действует со следующей загрузки уровня."),
    o("system.video.shadowquality", G::Video, Basic, K::Int { min: 0, max: 6 }, D::Int(6),
        "Качество теней", "0 — без теней, 1 — пятно, 2–6 — тень по форме тела.",
        "R: sub_43DE80, sub_43E140, sub_451270, sub_4516E0, sub_47FFE0; W: sub_40A230", Applied,
        "0 — NullShadow (без теней), 1 — SimpleShadow (sub_451D30): пятно simpleshadow.tga по габариту меша в базисе света (sub_451F10), 2…6 — ComplexShadow: силуэт со стороной 1 << качество (4…64). Порт строит пятно тем же четырёхугольником, что силуэт; проекции на неровности геометрии (vt[17]) нет."),
    o("system.video.shadowrate", G::Video, Advanced, K::Float { min: 0.0, max: 1.0 }, D::Float(0.1),
        "Период обновления теней, с", "Как часто пересчитывается тень: меньше — плавнее.",
        "R: sub_43CE20, sub_43CF30", Applied, "На экране настроек оригинала ползунка нет."),
];

/// Ключи оригинала, снятые с поддержки ({ОТСТ решение владельца}): устаревшее железо 2000-х и никем не читаемое. В каталоге их нет, при чтении файла они игнорируются, при записи пропадают. Зеркало `kdgame::core::config::RETIRED_KEYS`.
pub const RETIRED_KEYS: &[&str] = &[
    "game.cursor_refreshtime",
    "game.mark_exit_zone",
    "game.mark_lands",
    "game.player",
    "game.show_banner",
    "game.show_fos",
    "system.net.refreshtime",
    "system.sound.type",
    "system.sound.update_freq",
    "system.video.bpp",
    "system.video.device",
    "system.video.driver",
    "system.video.freq",
    "system.video.intel",
    "system.video.mipmap",
    "system.video.texquality",
    "system.video.tl_optimization",
    "system.video.triple",
    "system.video.usecompressing",
    "system.video.width",
    "system.video.height",
    "system.video.windowed",
];

/// Ссылка на раздел справки ключа (`docs/wiki/<группа>.md#<якорь>`) для окна настроек; `None` — ключа нет в каталоге.
#[must_use]
pub fn help_url(key: &str) -> Option<String> {
    crate::wiki::help_url(key)
}

/// Описание ключа.
#[must_use]
pub fn find(key: &str) -> Option<&'static OptionDef> {
    OPTIONS.iter().find(|def| def.key == key)
}

/// Настройки группы в порядке показа (основные раньше редких, внутри — по метке).
#[must_use]
pub fn group_options(group: Group) -> Vec<&'static OptionDef> {
    let mut defs: Vec<_> = OPTIONS.iter().filter(|def| def.group == group).collect();
    defs.sort_by_key(|def| (def.level == Advanced, display_order(def.key)));
    defs
}

/// Порядок внутри группы: как расположены элементы на экранах игры, а не по алфавиту.
fn display_order(key: &str) -> usize {
    const ORDER: &[&str] = &[
        "port.window.mode",
        "port.window.width",
        "port.window.height",
        "system.video.gamma",
        "system.video.lightmaps",
        "system.video.shadowquality",
        "system.video.effectsquality",
        "game.sound.musicvol",
        "game.sound.effectsvol",
        "game.sound.ambientvol",
        "game.sound.voicesvol",
        "game.type",
        "game.anispeed",
        "game.environment",
        "game.camera_speed",
        "game.hidden_movement.enemy_related.move",
        "game.hidden_movement.enemy_related.shoot",
        "game.hidden_movement.friend_related.move",
        "game.hidden_movement.friend_related.shoot",
        "game.hidden_movement.neutral_related.move",
        "game.hidden_movement.neutral_related.shoot",
        "game.hidden_movement.civilian_humans_traders.move",
        "game.hidden_movement.civilian_humans_traders.shoot",
        "game.hidden_movement.civilian_vehicles.move",
        "game.hidden_movement.civilian_vehicles.shoot",
        "game.mark_path",
        "game.mark_wave_front",
    ];
    ORDER
        .iter()
        .position(|candidate| *candidate == key)
        .unwrap_or(ORDER.len())
}

/// Флаги запуска игры, которых у оригинала нет (у `kdgame.exe` 1.64 все флаги командной строки мертвы,
/// `sub_43D2D0`). Не ключи `system.cfg`: окно `Options` хранит их отдельно (`launcher.cfg`) и добавляет
/// в командную строку при «Запуск игры».
#[derive(Clone, Copy, Debug)]
pub struct LaunchFlag {
    pub id: &'static str,
    pub arg: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub level: Level,
}

pub const LAUNCH_FLAGS: &[LaunchFlag] = &[
    LaunchFlag {
        id: "nointro",
        arg: "-nointro",
        label: "Пропускать заставки при запуске",
        hint: "Без роликов перед меню.",
        level: Basic,
    },
    LaunchFlag {
        id: "nofilms",
        arg: "-nofilms",
        label: "Пропускать ролики в игре",
        hint: "Без роликов в игре; раздел «Ролики» в меню работает.",
        level: Basic,
    },
    LaunchFlag {
        id: "console",
        arg: "-console",
        label: "Консоль на тильде",
        hint: "Консоль на ~ только на этот запуск.",
        level: Advanced,
    },
    LaunchFlag {
        id: "path_preview",
        arg: "-path-preview",
        label: "Предпросмотр пути под курсором",
        hint: "Маршрут до клетки под курсором ещё до приказа. Включает режим разработчика.",
        level: Advanced,
    },
    LaunchFlag {
        id: "freelook",
        arg: "-freelook",
        label: "Свободный осмотр мышью",
        hint: "Мышь вращает камеру, T переключает режим. Включает режим разработчика.",
        level: Advanced,
    },
    LaunchFlag {
        id: "sandbox",
        arg: "-sandbox",
        label: "Песочница",
        hint: "Ходить и стрелять без очерёдности ходов. Включает режим разработчика.",
        level: Advanced,
    },
    LaunchFlag {
        id: "possess_any",
        arg: "-possess-any",
        label: "Управлять любым телом",
        hint: "Управлять любым персонажем, не только отрядом. Включает режим разработчика.",
        level: Advanced,
    },
    LaunchFlag {
        id: "autoturn",
        arg: "-autoturn",
        label: "Автоматически завершать ход игрока",
        hint: "Ход игрока завершается сам, ходит только ИИ. Включает режим разработчика.",
        level: Advanced,
    },
    LaunchFlag {
        id: "debugport",
        arg: "-debugport 7777",
        label: "Отладочный порт 7777",
        hint:
            "Отладка живой игры через порт 7777 (tools/kdr_debug.py). Включает режим разработчика.",
        level: Advanced,
    },
    LaunchFlag {
        id: "notriggers",
        arg: "-notriggers",
        label: "Без сюжета",
        hint: "Карта без сюжета: ни триггеров, ни заданий.",
        level: Advanced,
    },
];

fn def_text(def: Def) -> String {
    match def {
        Def::Int(v) => v.to_string(),
        Def::Float(v) => format!("{v}"),
        Def::Text("") => "«»".to_owned(),
        Def::Text(v) => format!("«{v}»"),
    }
}

fn range_text(kind: Kind) -> String {
    match kind {
        Kind::Bool => "0/1".to_owned(),
        Kind::Int { min, max } if max == i64::MAX => format!("≥ {min}"),
        Kind::Int { min, max } => format!("{min}…{max}"),
        Kind::Float { min, max } => format!("{min}…{max}"),
        Kind::Choice(items) => format!("0…{}", items.len() - 1),
        Kind::Text => "текст".to_owned(),
    }
}

/// `docs/options-keys.md`: компактная таблица всех настроек. Колонка `Options.exe` показывает умолчание,
/// если оно отличается от реестра игры (8 ключей), иначе «=».
#[must_use]
pub fn render_markdown() -> String {
    let mut legacy = crate::Config::new();
    legacy.load_defaults();
    let mut out = String::new();
    out.push_str("# Настройки порта (`system.cfg`): все ключи\n\n");
    out.push_str(
        "Файлы (общие для игры и `kdrport-options`): ключи игры (`system.*`, `game.*`) — `<каталог игры>/kdrport_config/system.cfg`, у каждой игры свои; ключи порта (`port.*`) — `port.cfg` в папке пользователя KDRPort (macOS `~/Library/Application Support/KDRPort/`, Windows `%APPDATA%\\KDRPort\\`, Linux `~/.config/kdrport/`), одни на все игры. Для `port.*` общий файл главнее файла игры; пока общего файла нет, они читаются из файла игры, а при первом запуске переносятся из `system.cfg` последней выбранной установки (бывшее умолчание 1600×1200 — как «по экрану»), см. `options::port_config`. ",
    );
    out.push_str("Документ создаёт `options::catalog::render_markdown` (`cargo run -p options_ui -- --keys-md`); ");
    out.push_str("тест `catalog_doc_is_in_sync` следит, чтобы он не разошёлся с каталогом.\n\n");
    out.push_str("«Читает оригинал» — функции `kdgame.exe`, где стоит строка ключа (`R` — читатели, `W` — писатели экрана настроек). ");
    out.push_str("«Порт» — применяет ли ключ наш код. «Options.exe» — умолчание старого `Options.exe`, если оно другое.\n\n");
    out.push_str("| Ключ | Тип | Диапазон | Умолчание | Options.exe | Группа | Читает оригинал | Порт |\n|---|---|---|---|---|---|---|---|\n");
    for def in OPTIONS.iter() {
        let kind = match def.kind {
            Kind::Bool => "bool",
            Kind::Int { .. } | Kind::Choice(_) => "int",
            Kind::Float { .. } => "float",
            Kind::Text => "строка",
        };
        let legacy_default = if legacy.has_int(def.key) {
            Some(legacy.get_int(def.key, 0).to_string())
        } else if legacy.has_float(def.key) {
            Some(format!("{}", legacy.get_float(def.key, 0.0)))
        } else if legacy.has_str(def.key) {
            Some(format!("«{}»", legacy.get_str(def.key, "")))
        } else {
            None
        };
        let differs = match (&legacy_default, def_text(def.default)) {
            (Some(l), d) => *l != d,
            (None, _) => false,
        };
        let legacy_col = match (&legacy_default, differs) {
            (Some(l), true) => l.clone(),
            (Some(_), false) => "=".to_owned(),
            (None, _) => "—".to_owned(),
        };
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} | {} | {} | {}{} |",
            def.key,
            kind,
            range_text(def.kind),
            def_text(def.default),
            legacy_col,
            def.group.title(),
            if def.read_at.is_empty() {
                "—"
            } else {
                def.read_at
            },
            def.status.title(),
            if def.note.is_empty() {
                String::new()
            } else {
                format!(": {}", def.note)
            },
        );
    }
    out.push_str("\n## Параметры запуска порта (не ключи `system.cfg`)\n\n");
    out.push_str("У оригинала флаги командной строки мертвы (`sub_43D2D0`), эти добавлены портом; `kdrport-options` хранит выбор в `launcher.cfg` в папке пользователя KDRPort (рядом с `port.cfg`, один на все игры) и передаёт при «Запуск игры». ");
    out.push_str("Прочие флаги (`-level`, `-load`, `-config`, `-pose`, `-entry`, `-phase`, `-give`, `-rngseed`, `-seedanger`, `-scenario`, `-headless`, `-debugport`, `-fs`/`-windowed`) — только для разработчиков, см. `crates/kdgame/src/core/cli.rs`; `-fs`/`-windowed` перекрывают `port.window.mode` на один запуск.\n\n");
    out.push_str("| Флаг | Название | Происхождение |\n|---|---|---|\n");
    for flag in LAUNCH_FLAGS {
        let _ = writeln!(out, "| `{}` | {} | порт |", flag.arg, flag.label);
    }
    out.push_str("\n## Снятые с поддержки ключи оригинала ({ОТСТ решение владельца})\n\n");
    out.push_str("Устаревшее железо (DirectDraw/Direct3D 7, тройная буферизация, сжатие текстур, звуковой драйвер, сеть) и ключи, которых не читает даже оригинал. Порт их не регистрирует: при чтении игнорирует, при записи не пишет; в `Options` их нет. Файл порта отделён от оригинала, так что стоковому `Options.exe` это не мешает.\n\n");
    for key in RETIRED_KEYS {
        let _ = writeln!(out, "- `{key}`");
    }
    out.push_str("\n## Задачи (оригинал применяет, порт пока нет)\n\n");
    for def in OPTIONS.iter().filter(|d| d.status == NotApplied) {
        let _ = writeln!(out, "- `{}` — {}: {}", def.key, def.label, def.note);
    }
    out.push_str(&crate::keymap::render_markdown());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_sorted_as_the_writer_sorts_them() {
        let real: Vec<_> = OPTIONS.iter().map(|d| d.key).collect();
        let mut sorted = real.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(real, sorted);
        let original = OPTIONS
            .iter()
            .filter(|d| d.origin == Origin::Original)
            .count();
        assert_eq!(
            original,
            56 - RETIRED_KEYS.len(),
            "реестр игры sub_4908A0 (56 ключей) без снятых с поддержки"
        );
        assert_eq!(
            real.len(),
            original + 58,
            "плюс пятьдесят восемь ключей порта"
        );
    }

    #[test]
    fn every_options_exe_key_is_in_the_catalog() {
        let mut legacy = crate::Config::new();
        legacy.load_defaults();
        for key in [
            "system.video.driver",
            "system.video.device",
            "system.video.width",
            "system.video.height",
            "system.video.bpp",
            "system.video.freq",
            "system.video.texquality",
            "system.video.mipmap",
            "system.video.windowed",
            "system.video.intel",
            "system.video.reflection",
            "system.sound.type",
            "system.video.triple",
            "system.video.shadowquality",
            "system.video.usecompressing",
            "system.video.tl_optimization",
            "system.video.lightmaps",
            "game.environment",
            "game.dynamic_lights",
            "game.mark_path",
            "game.mark_lands",
            "game.mark_exit_zone",
            "game.mark_wave_front",
            "game.marks_on_walls",
            "game.helper",
            "game.type",
            "system.input.sensitivity",
            "system.video.gamma",
            "system.video.effectsquality",
            "system.net.refreshtime",
            "game.anispeed",
            "game.camera_speed",
            "game.animaquality",
            "game.mod",
        ] {
            assert!(
                find(key).is_some() || RETIRED_KEYS.contains(&key),
                "{key} знает Options.exe, а каталог — нет и в снятых его тоже нет"
            );
            assert!(
                legacy.has_int(key) || legacy.has_float(key) || legacy.has_str(key),
                "{key}: тест держит список ключей Options.exe в порядке"
            );
        }
    }

    /// E1 зависит от E2: пока включена «Всегда мирная музыка», «Не включать тяжёлую тему» недоступна; зависимость указывает на реальные ключи, остальные ключи свободны.
    #[test]
    fn heavy_theme_option_is_inactive_while_peace_only_is_on() {
        let (other, reason) = inactive_while("port.yolo.music_no_heavy").expect("зависимость");
        assert_eq!(other, "port.yolo.music_peace_only");
        assert!(!reason.is_empty());
        assert!(OPTIONS.iter().any(|d| d.key == other));
        assert!(inactive_while("port.yolo.music_peace_only").is_none());
        assert!(inactive_while("game.type").is_none());
    }

    #[test]
    fn defaults_stay_inside_their_ranges() {
        for def in OPTIONS {
            match (def.kind, def.default) {
                (Kind::Int { min, max }, Def::Int(v)) => assert!(
                    (min..=max).contains(&v)
                        || (v == crate::port_config::BY_SCREEN
                            && def.key.starts_with("port.window.")),
                    "{}",
                    def.key
                ),
                (Kind::Float { min, max }, Def::Float(v)) => {
                    assert!((min..=max).contains(&v), "{}", def.key)
                }
                (Kind::Choice(items), Def::Int(v)) => {
                    assert!((v as usize) < items.len(), "{}", def.key)
                }
                (Kind::Bool, Def::Int(v)) => assert!(v == 0 || v == 1, "{}", def.key),
                (Kind::Text, Def::Text(_)) => {}
                (kind, default) => panic!(
                    "{}: тип {kind:?} не подходит умолчанию {default:?}",
                    def.key
                ),
            }
        }
    }

    /// Все добавки порта (кроме окна и масштаба интерфейса, которые заменяют оригинальные) живут на вкладке YOLO, у каждой есть раздел, а вкладки «Диагностика» нет.
    #[test]
    fn port_additions_live_on_the_yolo_tab_in_known_sections() {
        let moved = [
            "port.console.enabled",
            "port.debug.enabled",
            "port.log.enabled",
            "port.loading.blur_background",
            "port.loading.native_size",
            "port.menu.blur_background",
            "port.menu.blur_brightness",
            "port.menu.native_size",
            "port.sound.hover_fallback",
        ];
        for key in moved {
            let def = OPTIONS.iter().find(|d| d.key == key).expect(key);
            assert_eq!(def.group, Group::Yolo, "{key}");
            assert_eq!(def.level, Level::Basic, "{key}");
            assert!(YOLO_SECTIONS.contains(&yolo_section(key)), "{key}");
            assert_ne!(
                yolo_section(key),
                "Затеи YOLO",
                "{key}: не привязан к port.yolo.enabled"
            );
        }
        assert!(!Group::TABS.contains(&Group::Diagnostics));
        assert!(OPTIONS.iter().all(|d| d.group != Group::Diagnostics));
        assert_eq!(Group::Yolo.title(), "YOLO");
    }

    /// Документ `docs/options-keys.md` — вывод [`render_markdown`]; расхождение чинит
    /// `cargo run -p options_ui -- --keys-md > docs/options-keys.md`.
    #[test]
    fn catalog_doc_is_in_sync() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/options-keys.md");
        let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            on_disk.replace("\r\n", "\n"),
            render_markdown(),
            "docs/options-keys.md устарел: cargo run -p options_ui -- --keys-md > docs/options-keys.md"
        );
    }
}
