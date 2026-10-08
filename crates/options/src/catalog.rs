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
    /// Диагностика: лог запуска и прочее для бета-тестов.
    Diagnostics,
    /// Устаревшее и служебное: видно только при «Показать все опции».
    Legacy,
}

impl Group {
    /// Группы, у которых есть собственная вкладка (все, кроме [`Group::Legacy`]).
    pub const TABS: [Group; 7] = [
        Group::Video,
        Group::Sound,
        Group::Input,
        Group::Gameplay,
        Group::Camera,
        Group::Interface,
        Group::Diagnostics,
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
            Status::NotApplied => "не применяется (задача)",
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
use Status::{Applied, NoEffect, NotApplied, Obsolete};

const OBSOLETE_VIDEO: &str = "Выбор видеоустройства DirectDraw/Direct3D 7 (2000-е). Порт рисует через wgpu на любой видеокарте и в окне любого размера, значение не читает.";

/// Все настройки, по алфавиту ключей (как их пишет `sub_48F120`).
pub const OPTIONS: &[OptionDef] = &[
    o("game.animaquality", G::Gameplay, Advanced, K::Float { min: 0.0, max: 1.0 }, D::Float(1.0),
        "Качество анимации", "Плотность выборки кадров анимации персонажей.",
        "R: sub_441F00, sub_4423B0", NotApplied,
        "Оригинал масштабирует выборку клипа; порт ключ не читает (его не показывает и экран настроек игры)."),
    o("game.anispeed", G::Gameplay, Basic, K::Float { min: 0.5, max: 5.0 }, D::Float(1.5),
        "Скорость анимации", "Скорость проигрывания анимации персонажей и ходьбы (у оригинала по умолчанию 1.5).",
        "R: sub_441F00, sub_4423B0, sub_47FED0; W: sub_409D70", Applied, ""),
    o("game.camera_speed", G::Camera, Basic, K::Float { min: 0.5, max: 5.0 }, D::Float(1.5),
        "Скорость камеры", "Скорость движения камеры при перемещении.",
        "R: sub_402CF0, sub_47FED0; W: sub_409DD0", Applied, ""),
    o("game.cursor_refreshtime", G::Legacy, Advanced, K::Float { min: 0.0, max: 5.0 }, D::Float(0.15),
        "Период обновления курсора, с", "",
        "", NoEffect, "Ключ зарегистрирован, но ни оригинал, ни порт его не читают."),
    o("game.dynamic_lights", G::Gameplay, Advanced, K::Bool, D::Int(1),
        "Динамическое освещение", "Подсветка от вспышек выстрелов и взрывов.",
        "R: sub_41EF70, sub_47FFE0; W: sub_409E70", NotApplied,
        "Оригинал кладёт флаг в уровень (sub_41EF70, поле +2268); в порте динамических источников света нет — задача."),
    o("game.environment", G::Gameplay, Basic, K::Bool, D::Int(1),
        "Фон на локациях", "Окружение за пределами игровой карты (небо, дали).",
        "R: sub_4133C0, sub_47FFE0; W: sub_409F70", Applied, ""),
    o("game.helper", G::Legacy, Advanced, K::Bool, D::Int(1),
        "Помощник", "",
        "W: sub_47A1F0", NoEffect, "Оригинал значение пишет, но нигде не читает; порт тоже."),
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
        "Следить за движением: враги", "Камера следует за ходом врагов.",
        "R: sub_47FDB0; W: sub_409F50", Applied, ""),
    o("game.hidden_movement.enemy_related.shoot", G::Camera, Basic, K::Bool, D::Int(1),
        "Следить за стрельбой: враги", "Камера показывает выстрелы врагов.",
        "R: sub_47FDB0; W: sub_409F30", Applied, ""),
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
    o("game.mark_exit_zone", G::Interface, Advanced, K::Bool, D::Int(1),
        "Показывать зоны перехода с локации", "Подсветка клеток выхода с карты.",
        "R: sub_408EE0; W: sub_40A000", NoEffect,
        "Экран настроек игры пишет один флажок сразу в три ключа; на уровне оригинал этот ключ не проверяет (sub_522910 отвечает «да»)."),
    o("game.mark_lands", G::Interface, Advanced, K::Bool, D::Int(1),
        "Показывать зону высадки из техники", "Подсветка клеток высадки из транспорта.",
        "R: sub_408EE0; W: sub_40A000", NoEffect,
        "Как и mark_exit_zone: на уровне оригинал ключ не проверяет."),
    o("game.mark_path", G::Interface, Basic, K::Bool, D::Int(1),
        "Показывать путь перемещения", "Подсветка маршрута идущего бойца.",
        "R: sub_409070; W: sub_40A200", Applied, ""),
    o("game.mark_wave_front", G::Interface, Basic, K::Bool, D::Int(1),
        "Показывать доступную область перемещений", "Подсветка клеток, до которых боец дойдёт за ход.",
        "R: sub_408EE0; W: sub_40A000", Applied, ""),
    o("game.marks_on_walls", G::Gameplay, Advanced, K::Bool, D::Int(1),
        "Следы на стенах", "Следы от пуль и взрывов на стенах и полу.",
        "R: sub_41EF70, sub_47FFE0; W: sub_40A040", NotApplied,
        "Оригинал кладёт флаг в уровень (sub_41EF70, поле +2269) и им гасит метки (sub_41DA60); порт метки рисует всегда — задача."),
    o("game.mod", G::Legacy, Advanced, K::Text, D::Text(""),
        "Модификация", "Каталог выбранной модификации в Mods/ (выбирается на вкладке «Модификации»).",
        "R: sub_477CF0, sub_4AEE60", Applied, ""),
    o("game.movies", G::Legacy, Advanced, K::Int { min: 0, max: i64::MAX }, D::Int(0),
        "Просмотренные ролики (маска)", "Служебное: битовая маска роликов, показанных в меню «Фильмы».",
        "R: sub_40C790, sub_40C880", Applied, "Не для ручной правки."),
    o("game.player", G::Legacy, Advanced, K::Text, D::Text("Player"),
        "Имя игрока", "",
        "", NoEffect, "Ключ зарегистрирован, но ни оригинал, ни порт его не читают."),
    o("game.show_banner", G::Legacy, Advanced, K::Bool, D::Int(0),
        "Показывать баннер", "",
        "", NoEffect, "Ключ зарегистрирован, но ни оригинал, ни порт его не читают."),
    o("game.show_fos", G::Legacy, Advanced, K::Bool, D::Int(0),
        "Показывать FOS", "",
        "", NoEffect, "Ключ зарегистрирован, но ни оригинал, ни порт его не читают."),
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
    p("port.loading.native_size", G::Video, Basic, K::Bool, D::Int(1),
        "Экран загрузки в родном размере", "Картинка загрузки 1:1 по центру окна, без ступенек от увеличения. Выключено — целым множителем на всё окно, как раньше.",
        "Ключ порта: у оригинала экрана 800×600 в окне нет."),
    p("port.log.enabled", G::Diagnostics, Basic, K::Bool, D::Int(1),
        "Записывать лог запуска", "Каждый запуск пишет файл logs/kdr_ДАТА_ВРЕМЯ.log рядом с игрой: при ошибке пришлите папку logs. Выключено — запуск без файла (то же даёт флаг -nolog).",
        "Ключ порта: у оригинала лога в файл нет."),
    p("port.menu.blur_background", G::Video, Basic, K::Bool, D::Int(1),
        "Размытый фон меню", "Поля вокруг главного меню заполняет размытая копия самого меню. Выключено — чёрные поля.",
        "Ключ порта: у оригинала полей нет (экран 800×600)."),
    p("port.ui.scale", G::Interface, Basic, K::Choice(UI_SCALE_MODES), D::Int(0),
        "Масштаб интерфейса в уровне", "Размер панелей, HUD и окон на карте: целым множителем. «Авто»: ×1 до окна 1920×1080, ×2 с 3840×2160, не меньше масштаба ОС. Меню масштабируется отдельно по размеру окна.",
        "Ключ порта: у оригинала фиксированный интерфейс 640×480. Режимы: авто, ×1…×4, как в ОС."),
    o("system.input.sensitivity", G::Input, Basic, K::Float { min: 0.5, max: 6.5 }, D::Float(1.7),
        "Чувствительность мыши", "Скорость курсора и прокрутки.",
        "R: sub_47FED0, sub_480BD0, sub_4AE070; W: sub_40A090", Applied, ""),
    o("system.net.refreshtime", G::Legacy, Advanced, K::Float { min: 0.0, max: 60.0 }, D::Float(3.0),
        "Период обновления сети, с", "",
        "", Obsolete, "Сетевой режим в игре вырезан; ключ нигде не читается."),
    o("system.sound.themes", G::Sound, Advanced, K::Bool, D::Int(1),
        "Музыкальные темы", "Играть музыку по ходу боя; выключите, если нужна только тишина между сценами.",
        "", Applied, "Порт читает ключ (level_music); у оригинала чтение не найдено перекрёстными ссылками."),
    o("system.sound.type", G::Legacy, Advanced, K::Int { min: 0, max: 8 }, D::Int(0),
        "Тип звукового драйвера", "",
        "", Obsolete, "Выбор звукового драйвера эпохи DirectSound; порт играет через cpal."),
    o("system.sound.update_freq", G::Legacy, Advanced, K::Float { min: 0.0, max: 10.0 }, D::Float(1.0),
        "Частота обновления звука", "",
        "", Obsolete, "Ключ нигде не читается."),
    o("system.video.bpp", G::Legacy, Advanced, K::Int { min: 0, max: 32 }, D::Int(32),
        "Глубина цвета", "", "R: sub_46BCE0, sub_4797D0, sub_4AE070", Obsolete, OBSOLETE_VIDEO),
    o("system.video.device", G::Legacy, Advanced, K::Int { min: 0, max: 8 }, D::Int(0),
        "Устройство Direct3D", "", "R: sub_46BCE0, sub_4797D0, sub_4AE070", Obsolete, OBSOLETE_VIDEO),
    o("system.video.driver", G::Legacy, Advanced, K::Int { min: 0, max: 8 }, D::Int(0),
        "Видеодрайвер DirectDraw", "", "R: sub_46BCE0, sub_4797D0, sub_4AE070", Obsolete, OBSOLETE_VIDEO),
    o("system.video.effectsquality", G::Video, Basic, K::Float { min: 0.0, max: 1.0 }, D::Float(1.0),
        "Качество эффектов", "Количество частиц у дыма, взрывов и следов.",
        "R: sub_47FFE0; W: sub_409EC0", Applied, ""),
    o("system.video.freq", G::Legacy, Advanced, K::Int { min: 0, max: 240 }, D::Int(0),
        "Частота обновления экрана", "", "R: sub_46BCE0, sub_4797D0, sub_4AE070", Obsolete, OBSOLETE_VIDEO),
    o("system.video.gamma", G::Video, Basic, K::Float { min: 0.5, max: 3.0 }, D::Float(0.8),
        "Гамма", "Яркость картинки (применяется сразу).",
        "R: sub_47FFE0, sub_480740, sub_4AE070; W: sub_409FC0", Applied, ""),
    o("system.video.height", G::Legacy, Advanced, K::Int { min: 0, max: 4320 }, D::Int(768),
        "Высота разрешения", "", "R: sub_4797D0", Obsolete,
        "Оригинал рисует в 800×600 независимо от этого ключа (sub_46BCE0); порт — в окне любого размера."),
    o("system.video.intel", G::Legacy, Advanced, K::Bool, D::Int(0),
        "Видеокарта INTEL", "", "", Obsolete, "Обход ошибок видеодрайверов Intel эпохи Direct3D 7."),
    o("system.video.lightmaps", G::Video, Basic, K::Bool, D::Int(1),
        "Карты освещения", "Запечённое освещение уровней.",
        "R: sub_41EF70, sub_420670, sub_4B2E00", Applied, ""),
    o("system.video.mipmap", G::Legacy, Advanced, K::Int { min: -1, max: 1 }, D::Int(-1),
        "Мипмэпинг", "", "R: sub_4AE070, sub_4AF0C0, sub_4B4560", Obsolete,
        "Режим фильтрации текстур Direct3D 7; порт сам строит уровни детализации."),
    o("system.video.reflection", G::Video, Advanced, K::Bool, D::Int(1),
        "Отражения", "Отражения на стёклах и полированных поверхностях.",
        "R: sub_4B2E00", NotApplied,
        "Оригинал читает ключ при создании материалов (sub_4B2E00); порт отражения рисует всегда — задача."),
    o("system.video.shadowquality", G::Video, Basic, K::Int { min: 0, max: 6 }, D::Int(6),
        "Качество теней", "Размер карты тени персонажа (0 — выкл, 6 — максимум).",
        "R: sub_43DE80, sub_43E140, sub_451270, sub_4516E0, sub_47FFE0; W: sub_40A230", Applied, ""),
    o("system.video.shadowrate", G::Video, Advanced, K::Float { min: 0.0, max: 1.0 }, D::Float(0.1),
        "Период обновления теней, с", "Как часто пересчитывается тень персонажа (меньше — плавнее, но дороже).",
        "R: sub_43CE20, sub_43CF30", Applied, "На экране настроек оригинала ползунка нет."),
    o("system.video.texquality", G::Legacy, Advanced, K::Int { min: 0, max: 10 }, D::Int(0),
        "Качество текстур", "", "R: sub_4AE070, sub_4AF0C0, sub_4B4560", Obsolete,
        "Снижение размера текстур ради видеопамяти 2000-х; на современных картах не нужно."),
    o("system.video.tl_optimization", G::Legacy, Advanced, K::Bool, D::Int(1),
        "T&L оптимизация", "", "R: sub_402650", Obsolete, "Аппаратная трансформация и освещение Direct3D 7."),
    o("system.video.triple", G::Legacy, Advanced, K::Bool, D::Int(0),
        "Тройная буферизация", "", "R: sub_46BCE0, sub_4AE070", Obsolete, "Режим цепочки показа DirectDraw; порт использует Fifo."),
    o("system.video.usecompressing", G::Legacy, Advanced, K::Bool, D::Int(1),
        "Сжатие текстур", "", "R: sub_4AE070, sub_4AF0C0", Obsolete, "Сжатие текстур DXT на лету (Direct3D 7)."),
    o("system.video.width", G::Legacy, Advanced, K::Int { min: 0, max: 7680 }, D::Int(1024),
        "Ширина разрешения", "", "R: sub_4797D0", Obsolete,
        "Оригинал рисует в 800×600 независимо от этого ключа (sub_46BCE0); порт — в окне любого размера."),
    o("system.video.windowed", G::Video, Basic, K::Bool, D::Int(0),
        "Запуск в окне", "Выключено — полноэкранный режим.",
        "R: sub_46BCE0, sub_4797D0, sub_4AE070", Applied, ""),
];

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
        "system.video.windowed",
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
        hint: "Не играть сюжетные ролики.",
        level: Basic,
    },
    LaunchFlag {
        id: "console",
        arg: "-console",
        label: "Консоль отладки",
        hint: "Показывать консольное окно с журналом.",
        level: Advanced,
    },
    LaunchFlag {
        id: "path_preview",
        arg: "-path-preview",
        label: "Предпросмотр пути под курсором",
        hint: "Рисовать маршрут до клетки под курсором ещё до приказа (отладка путей).",
        level: Advanced,
    },
    LaunchFlag {
        id: "freelook",
        arg: "-freelook",
        label: "Свободный осмотр мышью",
        hint: "Мышь вращает камеру; клавиша T переключает режим.",
        level: Advanced,
    },
    LaunchFlag {
        id: "sandbox",
        arg: "-sandbox",
        label: "Песочница (вне боя на весь уровень)",
        hint: "Тело можно водить и стрелять без структуры ходов.",
        level: Advanced,
    },
    LaunchFlag {
        id: "possess_any",
        arg: "-possess-any",
        label: "Управлять любым телом",
        hint: "Курсор выбирает любое тело, не только отряд (отладка).",
        level: Advanced,
    },
    LaunchFlag {
        id: "autoturn",
        arg: "-autoturn",
        label: "Автоматически завершать ход игрока",
        hint: "Для запуска без клавиатуры: ходят только стороны ИИ.",
        level: Advanced,
    },
    LaunchFlag {
        id: "notriggers",
        arg: "-notriggers",
        label: "Без сюжета (пустая кампания)",
        hint: "Ни триггеров, ни квестов: уровень живёт без сценария.",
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
        "Файл порта: `<каталог игры>/kdr_config/system.cfg` (общий для игры и `kdr-options`). ",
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
    out.push_str("У оригинала флаги командной строки мертвы (`sub_43D2D0`), эти добавлены портом; `kdr-options` хранит выбор в `kdr_config/launcher.cfg` и передаёт при «Запуск игры». ");
    out.push_str("Прочие флаги (`-level`, `-load`, `-config`, `-pose`, `-entry`, `-phase`, `-give`, `-rngseed`, `-seedanger`, `-scenario`, `-headless`, `-debugport`, `-fs`/`-windowed`) — только для разработчиков, см. `crates/kdgame/src/core/cli.rs`; `-fs`/`-windowed` дублируют `system.video.windowed`.\n\n");
    out.push_str("| Флаг | Название | Происхождение |\n|---|---|---|\n");
    for flag in LAUNCH_FLAGS {
        let _ = writeln!(out, "| `{}` | {} | порт |", flag.arg, flag.label);
    }
    out.push_str("\n## Задачи (оригинал применяет, порт пока нет)\n\n");
    for def in OPTIONS.iter().filter(|d| d.status == NotApplied) {
        let _ = writeln!(out, "- `{}` — {}: {}", def.key, def.label, def.note);
    }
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
        assert_eq!(original, 56, "реестр игры sub_4908A0 — ровно 56 ключей");
        assert_eq!(real.len(), 56 + 4, "плюс четыре ключа порта");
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
                find(key).is_some(),
                "{key} знает Options.exe, а каталог — нет"
            );
            assert!(
                legacy.has_int(key) || legacy.has_float(key) || legacy.has_str(key),
                "{key}: тест держит список ключей Options.exe в порядке"
            );
        }
    }

    #[test]
    fn defaults_stay_inside_their_ranges() {
        for def in OPTIONS {
            match (def.kind, def.default) {
                (Kind::Int { min, max }, Def::Int(v)) => {
                    assert!((min..=max).contains(&v), "{}", def.key)
                }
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
