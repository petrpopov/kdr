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
        "port.yolo.pathfinding" | "port.yolo.run_accuracy_penalty" => "Тактика",
        _ => "Затеи YOLO",
    }
}

/// Зависимость контролов: пока включён ключ `.0`, ключ `key` недоступен для правки (серый), причина — `.1`. Движок при этом тоже игнорирует `key`.
#[must_use]
pub fn inactive_while(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        "port.yolo.music_no_heavy" => Some((
            "port.yolo.music_peace_only",
            "Недоступно: «Всегда мирная музыка» включена и перекрывает эту опцию.",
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
    "Полный экран (без рамки)",
    "Полный экран (эксклюзивный, только точный режим монитора)",
];

const PATHFINDING_MODES: &[&str] = &[
    "Как в оригинале (волна и спуск)",
    "A* (по гексам)",
    "Меньше поворотов (прямые пути)",
];
const SCANNER_MODES: &[&str] = &["Импульс 1.64", "Как в доремастере"];

const UI_SCALE_MODES: &[&str] = &[
    "Авто (по размеру окна и масштабу ОС)",
    "×1",
    "×2",
    "×3",
    "×4",
    "Как в ОС",
];

use Def as D;
use Group as G;
use Kind as K;
use Level::{Advanced, Basic};
use Status::{Applied, NotApplied};

/// Все настройки, по алфавиту ключей (как их пишет `sub_48F120`).
pub const OPTIONS: &[OptionDef] = &[
    o("game.animaquality", G::Video, Basic, K::Float { min: 0.0, max: 1.0 }, D::Float(1.0),
        "Качество анимации", "Чем выше, тем ровнее шаг обновления тел при повороте на месте; ниже — больший случайный разброс (±1/(124·q) с). 0 — разброс выключен.",
        "R: sub_441F00, sub_4423B0; читатель поля: sub_44AF50", Applied,
        "Разброс метки времени обновления тела: dt поворота на месте = кадр − (r−0.5)/(62·q). Анимация и ходьба идут по истинному времени."),
    o("game.anispeed", G::Gameplay, Basic, K::Float { min: 0.5, max: 5.0 }, D::Float(1.5),
        "Скорость анимации", "Скорость проигрывания анимации персонажей и ходьбы (у оригинала по умолчанию 1.5).",
        "R: sub_441F00, sub_4423B0, sub_47FED0; W: sub_409D70", Applied, ""),
    o("game.camera_speed", G::Camera, Basic, K::Float { min: 0.5, max: 5.0 }, D::Float(1.5),
        "Скорость камеры", "Скорость движения камеры при перемещении.",
        "R: sub_402CF0, sub_47FED0; W: sub_409DD0", Applied, ""),
    o("game.dynamic_lights", G::Gameplay, Advanced, K::Bool, D::Int(1),
        "Динамическое освещение", "Затухающие светящиеся пятна от вспышек выстрелов и взрывов и плавное нарастание и спад яркости следов (пятна крови, отметины). Без флага такие следы остаются белыми, плотными и без спада.",
        "R: sub_41EF70, sub_47FFE0, sub_414F30; W: sub_409E70", Applied,
        "Настоящих ламп у оригинала нет (SetLight не вызывается): «динамический свет» — декали dynlight/flash_dynlight (смешивание one one) с временем жизни. Флаг пишется в уровень (sub_41EF70, поле +2268); читает его покадровое обновление декалей sub_414F30: у dmark и blood включает перекраску вершин и спад по SwitchTime; у splash линейный спад идёт всегда. Порт читает флаг при создании декали (particles/factory.rs). Проекции декалей на геометрию (sub_424360) у порта нет — это отдельная задача."),
    o("game.environment", G::Gameplay, Basic, K::Bool, D::Int(1),
        "Фон на локациях", "Окружение за пределами игровой карты (небо, дали).",
        "R: sub_4133C0, sub_47FFE0; W: sub_409F70", Applied, ""),
    o("game.helper", G::Gameplay, Basic, K::Bool, D::Int(1),
        "Подсказки помощника", "Окна-подсказки «Помощника» КДР 1.8 (новая игра, новый герой, игровой экран, торговля, журнал, первый враг и т.д.). Новая игра включает ключ заново. У ремастера и «Власти Закона» Помощника в игре нет — ключ ни на что не влияет.",
        "R: sub_509150; W: sub_4D4000, sub_5AB340", Applied,
        "Живой только у доремастера (`game.exe`): sub_509150 читает его перед каждым показом, sub_4D4000 пишет 1 при новой игре. В `kdgame.exe` 1.64 ключ читает лишь мёртвый код помощника (sub_522910(8) из sub_52FA00) и пишет новая игра (sub_47A1F0): менеджера помощников в образе нет (docs/spec-b3a-helper.md)."),
    o("game.hidden_movement.civilian_humans_traders.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: гражданские и торговцы", "Камера следует за ходящими гражданскими, даже когда их не видно.",
        "R: sub_47FDB0; W: sub_409E50", Applied, ""),
    o("game.hidden_movement.civilian_humans_traders.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: гражданские и торговцы", "Камера показывает выстрелы гражданских.",
        "R: sub_47FDB0; W: sub_409E30", Applied, ""),
    o("game.hidden_movement.civilian_vehicles.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: гражданская техника", "Камера следует за ездой гражданской техники.",
        "R: sub_47FDB0; W: sub_40A280", Applied, ""),
    o("game.hidden_movement.civilian_vehicles.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: гражданская техника", "Камера показывает выстрелы гражданской техники.",
        "R: sub_47FDB0; W: sub_40A260", Applied, ""),
    o("game.hidden_movement.enemy_related.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: враги", "Камера следует за ходом врагов. Эта же галка решает и показ выстрелов врагов (так в оригинале).",
        "R: sub_47FDB0, sub_50DC20; W: sub_409F50", Applied,
        "Камеру хода ИИ строит sub_50DC20 по таблице ключей off_7035F8, где индексы 9 и 10 указывают на ОДИН ключ — этот: он зажигает и бит хода, и бит выстрела врагов."),
    o("game.hidden_movement.enemy_related.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: враги", "Камера показывает выстрелы врагов. У оригинала галка ничего не меняет: выстрелы врагов следуют галке «Следить за движением: враги».",
        "R: sub_47FDB0; W: sub_409F30", Applied,
        "Ошибка оригинала, порт её повторяет: таблица ключей off_7035F8 на месте этого ключа повторяет указатель на enemy_related.move, так что ключ читает только вкладка настроек (sub_47FDB0), камера хода ИИ (sub_50DC20) — нет."),
    o("game.hidden_movement.friend_related.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: союзники", "Камера следует за ходом союзников.",
        "R: sub_47FDB0; W: sub_409D10", Applied, ""),
    o("game.hidden_movement.friend_related.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: союзники", "Камера показывает выстрелы союзников.",
        "R: sub_47FDB0; W: sub_409CF0", Applied, ""),
    o("game.hidden_movement.neutral_related.move", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за движением: нейтральные", "Камера следует за ходом нейтральных.",
        "R: sub_47FDB0; W: sub_40A140", Applied, ""),
    o("game.hidden_movement.neutral_related.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: нейтральные", "Камера показывает выстрелы нейтральных.",
        "R: sub_47FDB0; W: sub_40A120", Applied, ""),
    o("game.mark_path", G::Interface, Basic, K::Bool, D::Int(1),
        "Показывать путь перемещения", "Подсветка маршрута идущего бойца.",
        "R: sub_409070; W: sub_40A200", Applied, ""),
    o("game.mark_wave_front", G::Interface, Basic, K::Bool, D::Int(1),
        "Показывать доступную область перемещений", "Подсветка клеток, до которых боец дойдёт за ход.",
        "R: sub_408EE0; W: sub_40A000", Applied, ""),
    o("game.marks_on_walls", G::Gameplay, Advanced, K::Bool, D::Int(1),
        "Следы на стенах", "Следы от пуль и взрывов на стенах и полу, пятна крови. Действует на новые эффекты сразу.",
        "R: sub_41EF70, sub_47FFE0; W: sub_40A040", Applied,
        "Оригинал кладёт флаг в уровень (sub_41EF70, поле +2269): без него метка не проецируется на геометрию (sub_41DA60). Порт при выключенном флаге не строит декали MarkEffect (следы от пуль, взрывов, кровь). Вывод по коду, живой замер не делался."),
    o("game.mod", G::Legacy, Advanced, K::Text, D::Text(""),
        "Модификация", "Каталог выбранной модификации в Mods/ (выбирается на вкладке «Модификации»).",
        "R: sub_477CF0, sub_4AEE60", Applied, ""),
    o("game.movies", G::Legacy, Advanced, K::Int { min: 0, max: i64::MAX }, D::Int(0),
        "Просмотренные ролики (маска)", "Служебное: битовая маска роликов, показанных в меню «Фильмы».",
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
        "Сложность игры", "Изменение вступит в силу только при старте новой игры.",
        "R: sub_50E530, sub_54AE70", Applied, ""),
    p("port.console.enabled", G::Yolo, Basic, K::Bool, D::Int(0),
        "Консоль на тильде", "Консоль сверху (клавиша «Открыть консоль», по умолчанию ~) открывается и без режима разработчика, но без него работают только безопасные команды: help, level, get, find, team, npcs, enemies, factions, guns, ammo, implants. Читерские (god, possess, give, set, heal, kill и др.) отвечают «нужен режим разработчика». Выключено — консоль доступна только в режиме разработчика. Читы Q/A/O, вселение P и прочие отладочные клавиши этим ключом не включаются.",
        "Ключ порта: у оригинала консоли нет."),
    p("port.debug.enabled", G::Yolo, Basic, K::Bool, D::Int(0),
        "Режим разработчика", "Включает отладочные клавиши в игре: читы Q (неуязвимость), A (здоровье), O (очки действия), тильда ~ (консоль сверху: help, give, get/set и др.), P (управлять любым), F11 или \\ (снимок сцены) и X (инспектор гекса под курсором: номер, координаты, что на нём; Shift+X или Ctrl+клик пишут строку в лог). Выключено — эти клавиши ничего не делают. Запуск с отладочным флагом (-sandbox, -debugport и др.) включает режим на этот сеанс сам.",
        "Ключ порта: у оригинала отладочных клавиш нет."),
    p("port.loading.blur_background", G::Yolo, Basic, K::Bool, D::Int(0),
        "Размытый фон экрана загрузки", "Поля вокруг картинки загрузки (она показывается в родном размере) заполняет размытая копия самой картинки, как у меню. Яркость задаёт ползунок «Яркость размытого фона». Выключено — чёрные поля, как раньше.",
        "Ключ порта: у оригинала экрана 800×600 в окне нет."),
    p("port.loading.native_size", G::Yolo, Basic, K::Bool, D::Int(1),
        "Экран загрузки в родном размере", "Картинка загрузки 1:1 по центру окна, без ступенек от увеличения. Выключено — целым множителем на всё окно, как раньше.",
        "Ключ порта: у оригинала экрана 800×600 в окне нет."),
    p("port.log.enabled", G::Yolo, Basic, K::Bool, D::Int(1),
        "Записывать лог запуска", "Каждый запуск пишет файл kdrport_logs/kdr_ДАТА_ВРЕМЯ.log рядом с игрой: при ошибке пришлите папку kdrport_logs. Выключено — запуск без файла (то же даёт флаг -nolog).",
        "Ключ порта: у оригинала лога в файл нет."),
    p("port.menu.blur_background", G::Yolo, Basic, K::Bool, D::Int(1),
        "Размытый фон меню", "Поля вокруг главного меню заполняет размытая копия самого меню. Выключено — чёрные поля.",
        "Ключ порта: у оригинала полей нет (экран 800×600)."),
    p("port.menu.blur_brightness", G::Yolo, Basic, K::Int { min: 20, max: 100 }, D::Int(60),
        "Яркость размытого фона", "Насколько светлым будет размытый фон по краям меню (и экрана загрузки, если размытие там включено), в процентах от яркости картинки: 60 — как было, 100 — без затемнения.",
        "Ключ порта: у оригинала полей нет."),
    p("port.menu.native_size", G::Yolo, Basic, K::Bool, D::Int(0),
        "Главное меню в родном размере", "Меню 800×600 показывается 1:1 по центру окна, как экран загрузки: мельче, без ступенек от увеличения. Поля вокруг заполняет размытый фон (если он включён выше), иначе чёрные. Выключено — меню целым множителем на всё окно, как раньше.",
        "Ключ порта: у оригинала окно всегда 800×600 и меню 1:1."),
    p("port.sound.hover_fallback", G::Yolo, Basic, K::Bool, D::Int(0),
        "Звук при наведении на кнопки", "Кнопки без своего звука наведения (окно настроек, часть окон игры) играют тот же звук, что кнопки журнала на J. Выключено — молчат, как в оригинале. Кнопки, у которых звук наведения задан данными (главное меню, журнал), играют его всегда.",
        "Ключ порта: у оригинала в окне настроек наведение молчит (слот button_sound_selected пуст)."),
    p("port.ui.scale", G::Interface, Basic, K::Choice(UI_SCALE_MODES), D::Int(0),
        "Масштаб интерфейса в уровне", "Размер панелей, HUD и окон на карте: целым множителем. «Авто»: ×1 до окна 1920×1080, ×2 с 3840×2160, не меньше масштаба ОС. Меню масштабируется отдельно по размеру окна.",
        "Ключ порта: у оригинала фиксированный интерфейс 640×480. Режимы: авто, ×1…×4, как в ОС."),
    p("port.window.height", G::Video, Basic, K::Int { min: 600, max: 4320 }, D::Int(0),
        "Высота окна", "По умолчанию — «по экрану»: на весь экран кадр равен разрешению монитора, в окне — окно 4/5 экрана в его пропорциях. Своё число: в окне — высота окна в точках системы (на экране с масштабом 200% окно в пикселях вдвое больше); на весь экран — высота кадра в пикселях: игра рисует картинку этого размера и растягивает на экран с сохранением пропорций, по бокам или сверху и снизу остаются чёрные полосы. Чем меньше кадр, тем быстрее игра; меньше 800×600 не бывает. Настройка общая для всех игр.",
        "Ключ порта: у оригинала размера окна нет, рендер закреплён на 800×600. Заменяет system.video.height (1024×768, которое никто не читал). 0 — по экрану (умолчание; прежнее умолчание 1600×1200 переносится как «по экрану»). Хранится в общем файле порта port.cfg."),
    p("port.window.maximized", G::Video, Advanced, K::Bool, D::Int(0),
        "Открывать окно развёрнутым", "Оконный режим: окно сразу занимает весь рабочий стол, но с рамкой и заголовком.",
        "Ключ порта."),
    p("port.window.mode", G::Video, Basic, K::Choice(WINDOW_MODES), D::Int(0),
        "Режим окна", "«Без рамки» — игра на весь экран без смены режима монитора: картинка рисуется в размере «ширина × высота» ниже и растягивается на экран (рекомендуется). «Эксклюзивный» переключает монитор на режим «ширина × высота», но только если у монитора есть ровно такой режим; иначе игра пишет об этом в журнал и идёт как «без рамки».",
        "Ключ порта: заменяет system.video.windowed (значение переносится при первом чтении)."),
    p("port.window.remember_size", G::Video, Advanced, K::Bool, D::Int(1),
        "Запоминать размер окна", "При выходе из оконного режима записывать размер, который вы задали рукой.",
        "Ключ порта."),
    p("port.window.width", G::Video, Basic, K::Int { min: 800, max: 7680 }, D::Int(0),
        "Ширина окна", "По умолчанию — «по экрану» (см. высоту). Своё число: в окне — ширина окна в точках системы; на весь экран — ширина кадра в пикселях: игра рисует картинку этого размера и растягивает на экран с сохранением пропорций. Меньше 800×600 не бывает. Настройка общая для всех игр.",
        "Ключ порта: заменяет system.video.width. 0 — по экрану (умолчание). Хранится в общем файле порта port.cfg."),
    p("port.yolo.big_squad", G::Yolo, Basic, K::Bool, D::Int(0),
        "Отряд больше шести", "Снимает предел отряда в шесть бойцов: в отряд можно набрать всех героев игры. Красные хексы выхода дорисовываются, чтобы встали все; аватарки сверх шести идут во втором столбике (его можно свернуть клавишей). Работает при включённом YOLO mode.",
        "Ключ порта: у оригинала предел «5 на категорию» (sub_5C64B0) и красных хексов выхода шесть."),
    p("port.yolo.carry_transport", G::Yolo, Basic, K::Bool, D::Int(0),
        "Транспорт едет с отрядом", "Взломанные роботы и машины, в которых ехал боец отряда, переезжают на следующую карту вместе с бойцами и встают на участок входа (бойцы при этом выходят из машины). В оригинале 1.64 заход на карту всю технику сносит. Работает при включённом YOLO mode.",
        "Ключ порта: у 1.64 заход на карту сносит технику (sub_5107C0), доремастерный game.exe её не сносил и ставил в тот же цикл посадки (sub_55A360)."),
    p("port.yolo.enabled", G::Yolo, Basic, K::Bool, D::Int(0),
        "YOLO mode", "Общий выключатель затей «по фану», которых нет в оригинале. Выключено — затеи раздела «Затеи YOLO» не работают. Остальные настройки на вкладке (вид, звук, отладка, журнал, консоль) — самостоятельные переключатели и от него не зависят.",
        "Ключ порта: у оригинала таких затей нет. Проверка в коде — kdgame::core::yolo::enabled()."),
    p("port.yolo.implant_extraction", G::Yolo, Basic, K::Bool, D::Int(0),
        "Извлечение имплантов с последствиями", "Вынуть имплант из слота имплантов можно только после вопроса «да/нет». Эффект импланта снимается; персонаж остаётся без хода и без стрельбы до конца этого хода, а затем три хода его характеристика, которую поднимал имплант, ниже исходной на полный бонус, на две трети, на треть и возвращается. Выключено — имплант вынимается молча и его бонус остаётся, как в оригинале. Работает только при включённом YOLO mode.",
        "Ключ порта: у оригинала вынутый имплант не отнимает бонус и ничего не стоит."),
    p("port.yolo.music_no_heavy", G::Yolo, Basic, K::Bool, D::Int(0),
        "Не включать тяжёлую тему боя", "Музыка боя не поднимается выше второй темы: третья (самая тяжёлая, когда сумма опасности видимых врагов больше 100) не включается, играет вторая. Сложность игры на тему не влияет, только враги в поле зрения. Выключено — три темы, как в оригинале. Не работает, пока включено «Всегда мирная музыка» (она сильнее).",
        "Ключ порта: у оригинала потолка темы нет (sub_50E110: пороги 50/100). Читает logic::audio::music."),
    p("port.yolo.music_peace_only", G::Yolo, Basic, K::Bool, D::Int(0),
        "Всегда мирная музыка", "Тема боя не включается никогда: враги музыку не меняют, играет мирная (первая) тема. Перекрывает «Не включать тяжёлую тему боя». Выключено — музыка по врагам, как в оригинале.",
        "Ключ порта: у оригинала такого нет (sub_50E110). Читает logic::audio::music."),
    p("port.yolo.pathfinding", G::Yolo, Basic, K::Choice(PATHFINDING_MODES), D::Int(0),
        "Поиск пути", "Как выбирается маршрут ходьбы и предпросмотр пути. «Как в оригинале» — спуск по волне. «A*» и «Меньше поворотов» дают маршрут той же длины, то есть с тем же расходом очков хода, но другой формы; «Меньше поворотов» старается идти прямыми отрезками. Действует только при включённом YOLO mode.",
        "Ключ порта: у оригинала один способ (sub_55A080 + sub_55A720). Проверка в коде — logic::path::PathAlgo::configured()."),
    p("port.yolo.push_ally", G::Yolo, Basic, K::Bool, D::Int(0),
        "Подвинуть союзника", "Как в Fallout 2: зажмите клавишу «Подвинуть» (по умолчанию D) и щёлкните по своему бойцу или мирному персонажу рядом с выбранным: он шагнёт на соседнюю свободную клетку, не на вашем пути и не рядом с врагом. В бою шаг стоит очков действия и вам, и тому, кого двигают; не хватает очков у любого из двух — отказ. Врагов подвинуть нельзя. Выключено — клавиша ничего не делает.",
        "Ключ порта: у оригинала такой возможности нет (его режим «обмен» Swap не подключён и меняет предметы, а не двигает тело)."),
    p("port.yolo.run_accuracy_penalty", G::Yolo, Basic, K::Int { min: 0, max: 300 }, D::Int(100),
        "Штраф точности за бег, %", "После бега точность бойца падает на 1 за каждую клетку пути, кроме первой, и восстанавливается в начале его хода, до 20 за ход. 100 — как в оригинале, 0 — бег точность не сбивает, 200 — падает вдвое сильнее и поэтому дольше восстанавливается. Шаг точность не сбивает; противники, как и в оригинале, за бег не штрафуются. Работает при включённом YOLO mode.",
        "Ключ порта: множитель штрафа DecAccuracyDrv (sub_5C0720: (клеток-1) × accuracy_fall_factor из unit_inv.txt); восстановление 20 за ход (sub_530710, 0x703EF4) не меняется. Читает logic::accuracy::run_penalty_percent."),
    p("port.yolo.scanner_mode", G::Yolo, Basic, K::Choice(SCANNER_MODES), D::Int(0),
        "Сканер", "«Импульс 1.64» — как в игре 1.64: ЛКМ по иконке сканера тратит очки действия и один раз проявляет тела вокруг сквозь стены. «Как в доремастере» — пока сканер активный предмет, люди и торговцы в обычном конусе зрения видны сквозь стены постоянно, без кнопки и без трат. Работает только при включённом YOLO mode.",
        "Ключ порта: доремастер game.exe sub_58F7D0/sub_58F930; 1.64 — sub_56B5D0/sub_5303D0."),
    p("port.yolo.undo_move", G::Yolo, Basic, K::Bool, D::Int(0),
        "Отмена хода", "Клавиша «Отменить ход» (по умолчанию Ctrl+Z) возвращает выбранного бойца на место до приказа идти и отдаёт потраченные очки действия, пока не случилось ничего необратимого: выстрел, бросок, дверь, подбор, лечение, смена стойки, замеченный враг, сработавший сценарий, смерть, конец хода. Выключено — клавиша ничего не делает.",
        "Ключ порта: у оригинала отмены хода нет."),
    p("port.yolo.voice_command_chance", G::Yolo, Basic, K::Int { min: 0, max: 100 }, D::Int(100),
        "Реплики при команде, % от обычного", "Насколько часто бойцы отзываются на приказ идти или атаковать: 100 — как в оригинале (шанс из sounds.txt), 50 — вдвое реже, 0 — молчат.",
        "Ключ порта: множитель шанса клетки move command / attack command (sub_445AD0). Действует при YOLO mode."),
    p("port.yolo.voice_lazy_npc_chance", G::Yolo, Basic, K::Int { min: 0, max: 100 }, D::Int(100),
        "Болтовня от безделья у NPC, % от обычного", "Насколько часто скучающие NPC (не отряд игрока) говорят фразу «lazy»: 100 — как в оригинале, 0 — молчат. Общий ползунок на всех NPC.",
        "Ключ порта: множитель шанса клетки lazy (sub_444510/sub_445AD0) для тел не стороны игрока."),
    p("port.yolo.voice_lazy_player_chance", G::Yolo, Basic, K::Int { min: 0, max: 100 }, D::Int(100),
        "Болтовня от безделья у отряда, % от обычного", "Насколько часто скучающие бойцы игрока говорят фразу «lazy»: 100 — как в оригинале, 0 — молчат. Общий ползунок на всех бойцов.",
        "Ключ порта: множитель шанса клетки lazy (sub_444510/sub_445AD0) для тел стороны игрока."),
    p("port.yolo.voice_miss_chance", G::Yolo, Basic, K::Int { min: 0, max: 100 }, D::Int(100),
        "Реплика после промахов, % от обычного", "Насколько часто боец ругается после трёх промахов подряд: 100 — как в оригинале, 0 — молчит.",
        "Ключ порта: множитель шанса клетки critical miss (sub_583B20 → sub_445AD0)."),
    p("port.yolo.voice_one_at_a_time", G::Yolo, Basic, K::Bool, D::Int(0),
        "Одна фоновая фраза за раз", "Болтовня от безделья, реплики при команде и после промахов не начинаются, пока кто-то ещё говорит. Выключено — разные бойцы могут говорить одновременно, как в оригинале.",
        "Ключ порта: у оригинала арбитраж только внутри банка одного тела (sub_444510)."),
    o("system.input.sensitivity", G::Input, Basic, K::Float { min: 0.5, max: 6.5 }, D::Float(1.7),
        "Чувствительность мыши", "Скорость курсора и прокрутки.",
        "R: sub_47FED0, sub_480BD0, sub_4AE070; W: sub_40A090", Applied, ""),
    o("system.sound.themes", G::Sound, Advanced, K::Bool, D::Int(1),
        "Музыкальные темы", "Музыка уровней. Выключено — вся музыка карты молчит, и мирная, и боевая (так у оригинала); громкость музыки и музыкальные затеи YOLO тогда ни на что не влияют. Действует сразу.",
        "", Applied, "Порт читает ключ (level_music); у оригинала чтение не найдено перекрёстными ссылками."),
    o("system.video.effectsquality", G::Video, Basic, K::Float { min: 0.0, max: 1.0 }, D::Float(1.0),
        "Качество эффектов", "Количество частиц у дыма, взрывов и следов.",
        "R: sub_47FFE0; W: sub_409EC0", Applied, ""),
    o("system.video.gamma", G::Video, Basic, K::Float { min: 0.5, max: 3.0 }, D::Float(0.8),
        "Гамма", "Яркость картинки (применяется сразу).",
        "R: sub_47FFE0, sub_480740, sub_4AE070; W: sub_409FC0", Applied, ""),
    o("system.video.lightmaps", G::Video, Basic, K::Bool, D::Int(1),
        "Карты освещения", "Запечённое освещение уровней.",
        "R: sub_41EF70, sub_420670, sub_4B2E00", Applied, ""),
    o("system.video.reflection", G::Video, Advanced, K::Bool, D::Int(1),
        "Отражения", "Отражения на стёклах и полированных поверхностях. Действует со следующей загрузки уровня.",
        "R: sub_4B2E00", Applied,
        "Оригинал кладёт флаг при создании материалов (sub_4B2E00), перебор проходов (sub_4B4CA0) пропускает tcGen reflection; порт отбрасывает такие проходы при сборке уровня. Действует со следующей загрузки уровня."),
    o("system.video.shadowquality", G::Video, Basic, K::Int { min: 0, max: 6 }, D::Int(6),
        "Качество теней", "0 — тени выключены, 1 — простое мягкое пятно под персонажем, 2–6 — тень-силуэт (чем больше, тем чётче; 6 — максимум). Действует со следующей загрузки уровня.",
        "R: sub_43DE80, sub_43E140, sub_451270, sub_4516E0, sub_47FFE0; W: sub_40A230", Applied,
        "0 — NullShadow (без теней), 1 — SimpleShadow (sub_451D30): пятно simpleshadow.tga по габариту меша в базисе света (sub_451F10), 2…6 — ComplexShadow: силуэт со стороной 1 << качество (4…64). Порт строит пятно тем же четырёхугольником, что силуэт; проекции на неровности геометрии (vt[17]) нет."),
    o("system.video.shadowrate", G::Video, Advanced, K::Float { min: 0.0, max: 1.0 }, D::Float(0.1),
        "Период обновления теней, с", "Как часто пересчитывается тень персонажа (меньше — плавнее, но дороже).",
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
        hint: "Не играть вступительные ролики перед меню.",
        level: Basic,
    },
    LaunchFlag {
        id: "nofilms",
        arg: "-nofilms",
        label: "Пропускать ролики в игре",
        hint: "Не играть ролики: ни заставки при запуске, ни ролик начала новой игры, ни ролики сценария. Видеотека в меню («Ролики») работает как обычно.",
        level: Basic,
    },
    LaunchFlag {
        id: "console",
        arg: "-console",
        label: "Консоль на тильде (на этот запуск)",
        hint: "Открывает консоль по клавише ~ на этот запуск, без записи в настройки. Без режима разработчика в ней работают только безопасные команды.",
        level: Advanced,
    },
    LaunchFlag {
        id: "path_preview",
        arg: "-path-preview",
        label: "Предпросмотр пути под курсором",
        hint: "Рисовать маршрут до клетки под курсором ещё до приказа (отладка путей). Действует и в новой игре из меню. Включает режим разработчика на этот запуск.",
        level: Advanced,
    },
    LaunchFlag {
        id: "freelook",
        arg: "-freelook",
        label: "Свободный осмотр мышью",
        hint: "Мышь вращает камеру; клавиша T переключает режим. Действует и в новой игре из меню. Включает режим разработчика на этот запуск.",
        level: Advanced,
    },
    LaunchFlag {
        id: "sandbox",
        arg: "-sandbox",
        label: "Песочница (вне боя на весь уровень)",
        hint: "Тело можно водить и стрелять без структуры ходов. Действует и в новой игре из меню. Включает режим разработчика на этот запуск.",
        level: Advanced,
    },
    LaunchFlag {
        id: "possess_any",
        arg: "-possess-any",
        label: "Управлять любым телом",
        hint: "Курсор выбирает любое тело, не только отряд (отладка). Действует и в новой игре из меню. Включает режим разработчика на этот запуск.",
        level: Advanced,
    },
    LaunchFlag {
        id: "autoturn",
        arg: "-autoturn",
        label: "Автоматически завершать ход игрока",
        hint: "Для запуска без клавиатуры: ходят только стороны ИИ. Действует и в новой игре из меню. Включает режим разработчика на этот запуск.",
        level: Advanced,
    },
    LaunchFlag {
        id: "debugport",
        arg: "-debugport 7777",
        label: "Отладочный порт 7777",
        hint: "Игра слушает 127.0.0.1:7777: python3 tools/kdr_debug.py спрашивает состояние живой игры, ставит паузу и делает шаги. Включает режим разработчика на этот запуск.",
        level: Advanced,
    },
    LaunchFlag {
        id: "notriggers",
        arg: "-notriggers",
        label: "Без сюжета (пустая кампания)",
        hint: "Ни триггеров, ни квестов: уровень живёт без сценария. Действует с запуска игры.",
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
        assert_eq!(real.len(), original + 31, "плюс тридцать один ключ порта");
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
