//! Раскладка клавиш: единый реестр действий игры и их переопределения из файла.
//!
//! Файл раскладки — `keys.cfg` в профиле выбранной установки (`crate::port_config`;
//! пока `port.cfg` нет — прежний `<каталог игры>/kdrport_config/keys.cfg`) ({ВЫВ} решение порта: у оригинала файла
//! раскладки нет — клавиши зашиты в `UsualInputManager::update`, `sub_56A420`, по таблице DIK
//! `byte_70DB88[256]`; единственный «переключатель» раскладки — флаг `alternate-sit-key` из
//! `scripts/version.txt` (`sub_55D7B0`), которого нет ни в одном паке). Формат — как у `system.cfg`:
//! `port.key.<действие> "Имя1 Имя2"\r\n`, имена — как у `winit::keyboard::KeyCode` (`KeyR`, `Enter`,
//! `NumpadAdd`, …, полный список — [`KEY_NAMES`]). Пустая строка `""` — действие без клавиши. В файл
//! попадают только переопределения; нет строки — клавиши по умолчанию ([`ActionDef::default`]).
//! Отдельный файл, а не ключи `system.cfg`: `system.cfg` — реестр игры (56 ключей, `sub_4908A0`) со
//! сверкой с дизассемблером, а раскладка растёт вместе с игрой и её не касается.
//!
//! Умолчания обязаны давать ровно прежнее поведение: тест `kdgame` сверяет их с прежней таблицей.
//! Реестр знает «живые» действия (их читает игра) и «заложенные» ([`ActionDef::live`] `false`) —
//! место под клавиши консоли и YOLO; заложенные в окне показаны, но не переназначаются.
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Имя файла раскладки рядом с `system.cfg`.
pub const FILE_NAME: &str = "keys.cfg";

/// Префикс ключа действия в файле.
pub const KEY_PREFIX: &str = "port.key.";

/// Путь файла раскладки по каталогу настроек (`kdrport_config`).
#[must_use]
pub fn keys_path(config_dir: &Path) -> PathBuf {
    config_dir.join(FILE_NAME)
}

/// Как действие читает клавишу.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Срабатывает на нажатие; автоповтор ОС не считается.
    Press,
    /// Срабатывает на нажатие, автоповтор считается (удержание ведёт действие ступень за ступенью).
    Repeat,
    /// Состояние «удерживается»: действует, пока клавиша зажата.
    Hold,
}

/// Откуда действие.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Клавиша оригинала (`sub_56A420` и соседи).
    Original,
    /// Добавка порта: в оригинале клавиши нет.
    Port,
    /// Отладочная добавка порта: работает только в режиме разработчика.
    Developer,
}

impl Origin {
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Origin::Original => "оригинал",
            Origin::Port => "порт",
            Origin::Developer => "отладка",
        }
    }
}

/// Раздел в окне «Управление».
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Squad,
    Fire,
    Screens,
    Camera,
    Port,
    Developer,
    Console,
}

impl Section {
    pub const ALL: [Section; 7] = [
        Section::Squad,
        Section::Fire,
        Section::Screens,
        Section::Camera,
        Section::Port,
        Section::Developer,
        Section::Console,
    ];

    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Section::Squad => "Отряд",
            Section::Fire => "Управление персонажем",
            Section::Screens => "UI",
            Section::Camera => "Камера и подписи",
            Section::Port => "Дополнительно",
            Section::Developer => "Режим разработчика",
            Section::Console => "Консоль",
        }
    }
}

/// Одно действие игры, на которое можно повесить клавиши.
#[derive(Clone, Copy, Debug)]
pub struct ActionDef {
    /// Имя действия: часть ключа `port.key.<id>` и ключ реестра.
    pub id: &'static str,
    pub section: Section,
    pub label: &'static str,
    pub hint: &'static str,
    pub mode: Mode,
    pub origin: Origin,
    /// Клавиши по умолчанию (имена из [`KEY_NAMES`]); несколько — равноправные.
    pub default: &'static [&'static str],
    /// Читает ли действие игра. `false` — место заложено (консоль, YOLO), в окне не переназначается.
    pub live: bool,
    /// Только с ключом запуска `--all` (отладка и редкое).
    pub advanced: bool,
    /// Срабатывает только вместе с Ctrl (клавиша задаёт букву; Ctrl не переназначается). С действием без Ctrl на той же клавише не конфликтует.
    pub ctrl: bool,
}

#[allow(clippy::too_many_arguments)]
const fn a(
    id: &'static str,
    section: Section,
    label: &'static str,
    hint: &'static str,
    mode: Mode,
    origin: Origin,
    default: &'static [&'static str],
) -> ActionDef {
    ActionDef {
        id,
        section,
        label,
        hint,
        mode,
        origin,
        default,
        live: true,
        advanced: matches!(origin, Origin::Developer),
        ctrl: false,
    }
}

use Mode::{Hold, Press, Repeat};
use Origin::{Developer, Original, Port};
use Section as S;

/// Все действия по порядку показа. Порядок решает и спор двух действий на одной клавише: раньше в списке — выигрывает.
pub const ACTIONS: &[ActionDef] = &[
    a("end_turn", S::Squad, "Передать ход", "Работает, пока виден значок конца хода.", Press, Original, &["Enter", "NumpadEnter"]),
    a("next_squad", S::Squad, "Следующий персонаж", "По кругу.", Press, Original, &["KeyN"]),
    a("hero_slot_1", S::Squad, "Персонаж 1", "Цифра выбирает персонажа отряда.", Press, Original, &["Digit1"]),
    a("hero_slot_2", S::Squad, "Персонаж 2", "", Press, Original, &["Digit2"]),
    a("hero_slot_3", S::Squad, "Персонаж 3", "", Press, Original, &["Digit3"]),
    a("hero_slot_4", S::Squad, "Персонаж 4", "", Press, Original, &["Digit4"]),
    a("hero_slot_5", S::Squad, "Персонаж 5", "", Press, Original, &["Digit5"]),
    a("hero_slot_6", S::Squad, "Персонаж 6", "", Press, Original, &["Digit6"]),
    a("hero_slot_7", S::Squad, "Персонаж 7", "", Press, Original, &["Digit7"]),
    a("hero_slot_8", S::Squad, "Персонаж 8", "", Press, Original, &["Digit8"]),
    a("hero_slot_9", S::Squad, "Значки 9", "9 и 0 не выбирают персонажей: с Ctrl или Alt они работают со списками значков, как в оригинале.", Press, Original, &["Digit9"]),
    a("hero_slot_10", S::Squad, "Значки 0", "", Press, Original, &["Digit0"]),
    a("bring_walker", S::Squad, "Довести персонажа до цели", "Выбранный персонаж продолжит путь к цели (с прошлого хода)", Press, Original, &["KeyC"]),
    a("run", S::Fire, "Бег / стойка", "Переключает бег и шаг.", Press, Original, &["KeyR"]),
    a("crouch", S::Fire, "Сесть / встать", "", Press, Original, &["KeyS"]),
    a("stand_up", S::Fire, "Встать", "", Press, Original, &["KeyW"]),
    a("reload", S::Fire, "Перезарядить", "", Press, Original, &["KeyE"]),
    a("aimshot", S::Fire, "Прицельный выстрел", "Режим огня.", Press, Original, &["Slash"]),
    a("snapshot", S::Fire, "Выстрел навскидку", "Режим огня.", Press, Original, &["Period"]),
    a("autoshot", S::Fire, "Очередь", "Режим огня.", Press, Original, &["Comma"]),
    a("fast_access", S::Fire, "Быстрый доступ к рюкзаку", "Переключает руки и ячейки быстрого доступа.", Press, Original, &["KeyB"]),
    a("prev_item", S::Fire, "Предыдущий предмет быстрого доступа", "", Press, Original, &["BracketLeft"]),
    a("next_item", S::Fire, "Следующий предмет быстрого доступа", "", Press, Original, &["BracketRight"]),
    a("hack_mode", S::Fire, "Взлом (удерживать)", "Пока зажата — курсор взлома. Режим до отмены включает кнопка на панели, снимает Esc.", Hold, Original, &["KeyH"]),
    a("swap_modifier", S::Fire, "Обмен (удерживать)", "Удержание — курсор обмена предметами.", Hold, Original, &["KeyG"]),
    a("journal", S::Screens, "Журнал", "", Press, Original, &["KeyJ"]),
    a("inventory", S::Screens, "Инвентарь", "", Press, Original, &["KeyI"]),
    a("menu", S::Screens, "Меню", "Внутриигровое меню.", Press, Original, &["KeyM"]),
    a("quick_save", S::Screens, "Быстрое сохранение", "", Press, Original, &["F5"]),
    a("quick_load", S::Screens, "Быстрая загрузка", "", Press, Original, &["F9"]),
    a("helper_hint", S::Screens, "Подсказка «Помощника»", "Повторить подсказку открытого экрана.", Press, Original, &["F1"]),
    a("messages_expand", S::Screens, "Лента сообщений: больше", "Удержание листает ступенями.", Repeat, Original, &["NumpadAdd"]),
    a("messages_collapse", S::Screens, "Лента сообщений: меньше", "", Repeat, Original, &["NumpadSubtract"]),
    a("camera_up", S::Camera, "Камера: вперёд (наклон вверх)", "С Shift стрелки вращают камеру.", Hold, Original, &["ArrowUp"]),
    a("camera_down", S::Camera, "Камера: назад (наклон вниз)", "", Hold, Original, &["ArrowDown"]),
    a("camera_left", S::Camera, "Камера: влево", "", Hold, Original, &["ArrowLeft"]),
    a("camera_right", S::Camera, "Камера: вправо", "", Hold, Original, &["ArrowRight"]),
    a("camera_raise", S::Camera, "Камера: выше", "", Hold, Original, &["PageUp"]),
    a("camera_lower", S::Camera, "Камера: ниже", "", Hold, Original, &["PageDown"]),
    a("center_camera", S::Camera, "Камера к выбранному персонажу", "Без выбора — к отряду.", Press, Original, &["Space"]),
    a("person_camera", S::Camera, "Вид из глаз", "", Press, Original, &["KeyY"]),
    a("roofs", S::Camera, "Крыши", "Показать или спрятать.", Press, Original, &["Home"]),
    a("show_labels", S::Camera, "Подписи над головами (удерживать)", "", Hold, Original, &["Tab"]),
    a("show_zones", S::Camera, "Зоны видимости (удерживать)", "", Hold, Original, &["KeyL"]),
    a("reset_camera", S::Port, "Сбросить камеру", "Сбросить вид камеры до состояния - посмотреть сверху на карту", Repeat, Port, &["KeyF"]),
    a("tactical_cursor", S::Port, "Свободная камера", "Свободный полет камеры, без ограничений по видимости, только при запуске с флагом -freelook.", Press, Port, &["KeyT"]),
    a("medikit", S::Port, "Аптечка", "Лечит выбранного персонажа аптечкой из рюкзака.", Press, Port, &["KeyK"]),
    a("squad_columns_show", S::Port, "Показать второй столбик персонажей (+)", "Только для включенной YOLO опции Отряд больше 6 человек", Press, Port, &["Equal"]),
    a("squad_columns_hide", S::Port, "Свернуть второй столбик персонажей (−)", "Только для включенной YOLO опции Отряд больше 6 человек", Press, Port, &["Minus"]),
    ActionDef {
        ctrl: true,
        ..a("undo_move", S::Port, "Отменить ход", "Только для включенной YOLO опции Отмена хода", Press, Port, &["KeyZ"])
    },
    ActionDef {
        ctrl: true,
        ..a("select_all", S::Port, "Выделить весь отряд", "Только для включенной YOLO опции Выделение всего отряда", Press, Port, &["KeyA"])
    },
    ActionDef {
        ctrl: true,
        ..a("sort_inventory", S::Port, "Сортировка инвентаря", "При открытом инвентаре сортирует и уплотняет предметы в рюкзаке и карманах", Press, Port, &["KeyS"])
    },
    a("fps_overlay", S::Port, "Счётчик кадров", "Показать счетчик кадров", Press, Port, &["KeyU"]),
    a("stats_overlay", S::Port, "Статистика игры", "Показать статистику убитых/квестов", Press, Port, &["KeyP"]),
    a("push_aside", S::Port, "Подвинуть NPC", "Подвинуть NPC если мешается (как в Fallout 2)", Hold, Port, &["KeyD"]),
    ActionDef {
        ctrl: true,
        ..a("possess_any", S::Developer, "Управлять любым", "Управлять любым персонажем.", Press, Developer, &["KeyP"])
    },
    a("god_squad", S::Developer, "Неуязвимость отряда", "", Press, Developer, &["KeyQ"]),
    a("cheat_health", S::Developer, "Здоровье отряда 999", "", Press, Developer, &["KeyA"]),
    a("cheat_mp", S::Developer, "Очки действия 999", "", Press, Developer, &["KeyO"]),
    ActionDef {
        ctrl: true,
        ..a("hex_inspector", S::Developer, "Инспектор хекса", "", Press, Developer, &["KeyX"])
    },
    a("scene_dump", S::Developer, "Снимок сцены", "С Shift — весь уровень.", Press, Developer, &["F11", "Backslash"]),
    a("console_toggle", S::Console, "Открыть консоль", "Открыть и закрыть консоль.", Press, Port, &["Backquote"]),
];

/// Имена клавиш, которые можно назначить: имена `winit::keyboard::KeyCode`. `Escape` не входит: он закрывает окна и выходит с уровня жёстко.
pub const KEY_NAMES: &[&str] = &[
    "KeyA",
    "KeyB",
    "KeyC",
    "KeyD",
    "KeyE",
    "KeyF",
    "KeyG",
    "KeyH",
    "KeyI",
    "KeyJ",
    "KeyK",
    "KeyL",
    "KeyM",
    "KeyN",
    "KeyO",
    "KeyP",
    "KeyQ",
    "KeyR",
    "KeyS",
    "KeyT",
    "KeyU",
    "KeyV",
    "KeyW",
    "KeyX",
    "KeyY",
    "KeyZ",
    "Digit0",
    "Digit1",
    "Digit2",
    "Digit3",
    "Digit4",
    "Digit5",
    "Digit6",
    "Digit7",
    "Digit8",
    "Digit9",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "PageUp",
    "PageDown",
    "Home",
    "End",
    "Insert",
    "Delete",
    "Backspace",
    "Tab",
    "Enter",
    "Space",
    "Minus",
    "Equal",
    "BracketLeft",
    "BracketRight",
    "Backslash",
    "Semicolon",
    "Quote",
    "Backquote",
    "Comma",
    "Period",
    "Slash",
    "Numpad0",
    "Numpad1",
    "Numpad2",
    "Numpad3",
    "Numpad4",
    "Numpad5",
    "Numpad6",
    "Numpad7",
    "Numpad8",
    "Numpad9",
    "NumpadAdd",
    "NumpadSubtract",
    "NumpadMultiply",
    "NumpadDivide",
    "NumpadDecimal",
    "NumpadEnter",
];

/// Действие по имени.
#[must_use]
pub fn find(id: &str) -> Option<&'static ActionDef> {
    ACTIONS.iter().find(|def| def.id == id)
}

/// Имя из [`KEY_NAMES`] (со статическим временем жизни) или `None`.
#[must_use]
pub fn known_key(name: &str) -> Option<&'static str> {
    KEY_NAMES.iter().copied().find(|known| *known == name)
}

/// Подпись клавиши действия: у действий с Ctrl — с модификатором (`Ctrl+Z`, на Mac `Cmd+Z`).
#[must_use]
pub fn action_key_title(def: &ActionDef, name: &str, mac: bool) -> String {
    let key = key_title(name);
    if !def.ctrl {
        key
    } else if mac {
        format!("Cmd+{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

/// Название клавиши для человека (`KeyR` → `R`, `NumpadAdd` → `Num +`).
#[must_use]
pub fn key_title(name: &str) -> String {
    if let Some(letter) = name.strip_prefix("Key") {
        return letter.to_owned();
    }
    if let Some(digit) = name.strip_prefix("Digit") {
        return digit.to_owned();
    }
    if let Some(rest) = name.strip_prefix("Numpad") {
        let sign = match rest {
            "Add" => "+",
            "Subtract" => "−",
            "Multiply" => "*",
            "Divide" => "/",
            "Decimal" => ".",
            other => other,
        };
        return format!("Num {sign}");
    }
    match name {
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        "ArrowLeft" => "←",
        "ArrowRight" => "→",
        "Minus" => "-",
        "Equal" => "=",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "Backquote" => "` (тильда)",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        other => other,
    }
    .to_owned()
}

/// Две и более действий на одной клавише.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub key: &'static str,
    /// Конфликт на комбинации Ctrl+клавиша.
    pub ctrl: bool,
    pub actions: Vec<&'static str>,
}

/// Раскладка: клавиши каждого действия плюс чужие строки файла (не теряются при записи).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    bindings: BTreeMap<&'static str, Vec<&'static str>>,
    extras: BTreeMap<String, String>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::defaults()
    }
}

/// Дублирующее сочетание для клавиатур Mac без отдельного ряда F-клавиш.
/// Комбинации действуют только при штатной привязке и не пишутся в keys.cfg.
#[derive(Clone, Copy, Debug)]
pub struct MacShortcut {
    pub key: &'static str,
    pub shift: bool,
    pub title: &'static str,
}

impl Keymap {
    #[must_use]
    pub fn mac_shortcut(&self, id: &str) -> Option<MacShortcut> {
        let (key, shift, title) = match id {
            "quick_save" => ("KeyS", true, "Cmd+Shift+S"),
            "quick_load" => ("KeyL", true, "Cmd+Shift+L"),
            "helper_hint" => ("Slash", false, "Cmd+/"),
            _ => return None,
        };
        // Не перехватывать переназначенное пользователем Cmd-действие.
        let conflict = ACTIONS.iter().any(|d| {
            d.ctrl
                && self.keys(d.id).contains(&key)
                && !(shift && d.id == "sort_inventory" && self.is_default(d.id))
        });
        (self.is_default(id) && !conflict).then_some(MacShortcut { key, shift, title })
    }

    #[must_use]
    pub fn binding_title(&self, def: &ActionDef, mac: bool) -> String {
        let keys = self.keys(def.id);
        if keys.is_empty() {
            return "—".to_owned();
        }
        let mut titles = Vec::new();
        if mac {
            if let Some(shortcut) = self.mac_shortcut(def.id) {
                titles.push(shortcut.title.to_owned());
            }
        }
        titles.extend(keys.iter().map(|name| action_key_title(def, name, mac)));
        titles.join(" / ")
    }

    /// Клавиши по умолчанию: ровно прежнее поведение игры.
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            bindings: ACTIONS
                .iter()
                .map(|def| (def.id, def.default.to_vec()))
                .collect(),
            extras: BTreeMap::new(),
        }
    }

    /// Разбирает текст `keys.cfg` поверх умолчаний. Правила те же, что у `system.cfg`: значение —
    /// первая пара `"…"`. Незнакомое имя клавиши пропускается; если из непустого значения не осталось
    /// ни одной клавиши — действие остаётся на умолчании (опечатка не должна отнимать управление).
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut keymap = Self::defaults();
        let bytes = text.as_bytes();
        let n = bytes.len();
        let mut i = 0usize;
        while i < n {
            while i < n && matches!(bytes[i], b'=' | b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            let key_start = i;
            while i < n && !matches!(bytes[i], b'=' | b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            if key_start == i {
                break;
            }
            let key = &text[key_start..i];
            let Some(open) = bytes[i..].iter().position(|b| *b == b'"') else {
                break;
            };
            let value_start = i + open + 1;
            let Some(close) = bytes[value_start..].iter().position(|b| *b == b'"') else {
                break;
            };
            let raw = &text[value_start..value_start + close];
            i = value_start + close + 1;
            keymap.set_raw(key, raw);
        }
        keymap
    }

    /// Читает файл; нет файла или не читается — умолчания.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => Self::parse(&String::from_utf8_lossy(&bytes)),
            Err(_) => Self::defaults(),
        }
    }

    fn set_raw(&mut self, key: &str, raw: &str) {
        let Some(def) = key.strip_prefix(KEY_PREFIX).and_then(find) else {
            self.extras.insert(key.to_owned(), raw.to_owned());
            return;
        };
        let mut keys: Vec<&'static str> = Vec::new();
        for name in raw.split_whitespace() {
            if let Some(known) = known_key(name) {
                if !keys.contains(&known) {
                    keys.push(known);
                }
            }
        }
        if keys.is_empty() && !raw.trim().is_empty() {
            return;
        }
        self.bindings.insert(def.id, keys);
    }

    /// Клавиши действия.
    ///
    /// # Panics
    /// Если действия нет в реестре (ошибка вызывающего).
    #[must_use]
    pub fn keys(&self, id: &str) -> &[&'static str] {
        let def = find(id).unwrap_or_else(|| panic!("действия {id} нет в реестре"));
        &self.bindings[def.id]
    }

    /// Ставит клавиши действия (повторы и незнакомые имена отбрасываются).
    ///
    /// # Panics
    /// Если действия нет в реестре.
    pub fn set(&mut self, id: &str, keys: &[&str]) {
        let def = find(id).unwrap_or_else(|| panic!("действия {id} нет в реестре"));
        let mut list: Vec<&'static str> = Vec::new();
        for name in keys {
            if let Some(known) = known_key(name) {
                if !list.contains(&known) {
                    list.push(known);
                }
            }
        }
        self.bindings.insert(def.id, list);
    }

    /// Возвращает действие к умолчанию.
    pub fn reset(&mut self, id: &str) {
        if let Some(def) = find(id) {
            self.bindings.insert(def.id, def.default.to_vec());
        }
    }

    /// Действие стоит на умолчании.
    #[must_use]
    pub fn is_default(&self, id: &str) -> bool {
        find(id).is_some_and(|def| self.bindings[def.id] == def.default)
    }

    /// Чужие строки файла.
    #[must_use]
    pub fn extras(&self) -> &BTreeMap<String, String> {
        &self.extras
    }

    /// Клавиши, висящие на двух и более живых действиях сразу (порядок — порядок реестра).
    #[must_use]
    pub fn conflicts(&self) -> Vec<Conflict> {
        let mut found: Vec<Conflict> = Vec::new();
        for def in ACTIONS.iter().filter(|def| def.live) {
            for key in &self.bindings[def.id] {
                match found
                    .iter_mut()
                    .find(|c| c.key == *key && c.ctrl == def.ctrl)
                {
                    Some(conflict) => conflict.actions.push(def.id),
                    None => found.push(Conflict {
                        key,
                        ctrl: def.ctrl,
                        actions: vec![def.id],
                    }),
                }
            }
        }
        found.retain(|c| c.actions.len() > 1);
        found
    }

    /// Чужие действия на клавишах этого действия: `(клавиша, другое действие)`.
    #[must_use]
    pub fn conflicts_of(&self, id: &str) -> Vec<(&'static str, &'static str)> {
        let mut out = Vec::new();
        for conflict in self.conflicts() {
            if conflict.actions.contains(&id) {
                for other in &conflict.actions {
                    if *other != id {
                        out.push((conflict.key, *other));
                    }
                }
            }
        }
        out
    }

    /// Текст `keys.cfg`: только переопределения, по алфавиту, `key "value"\r\n`; чужие строки сохраняются.
    #[must_use]
    pub fn serialize(&self) -> String {
        let mut lines: BTreeMap<String, String> = BTreeMap::new();
        for def in ACTIONS {
            if !self.is_default(def.id) {
                lines.insert(
                    format!("{KEY_PREFIX}{}", def.id),
                    self.bindings[def.id].join(" "),
                );
            }
        }
        for (key, raw) in &self.extras {
            lines.insert(key.clone(), raw.clone());
        }
        let mut out = String::new();
        for (key, value) in lines {
            let _ = write!(out, "{key} \"{value}\"\r\n");
        }
        out
    }

    /// Пишет файл, создавая каталог.
    ///
    /// # Errors
    /// Ошибка ввода-вывода.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.serialize())
    }
}

/// Раздел «Клавиши» документа `docs/options-keys.md`.
#[must_use]
pub fn render_markdown() -> String {
    let mut out = String::new();
    out.push_str(
        "\n## Клавиши (`keys.cfg` в папке пользователя KDRPort, одна раскладка на все игры)\n\n",
    );
    out.push_str("Файл раскладки отдельный от `system.cfg`: строки `port.key.<действие> \"Имя Имя\"`, имена клавиш — как у `winit::keyboard::KeyCode` (`KeyR`, `Enter`, `NumpadAdd`, …). Пустое значение — действие без клавиши, нет строки — клавиши по умолчанию; незнакомое имя пропускается. Окно `kdrport-options`, вкладка «Управление», переназначает клавиши захватом и предупреждает, если одна клавиша стоит на двух действиях (при споре выигрывает действие, стоящее раньше в таблице). Таблицу пишет `options::keymap::render_markdown`.\n\n");
    out.push_str("Не переназначаются: `Esc` (каскад закрытия окон и выход), модификаторы Shift/Ctrl/Alt/Cmd, клавиши внутри окон (подтверждение вопросов, ввод текста, окно сейвов, закрытие реплики).\n\n");
    out.push_str("| Действие | Название | Раздел | Режим | Откуда | Умолчание | Работает |\n|---|---|---|---|---|---|---|\n");
    for def in ACTIONS {
        let mode = match def.mode {
            Mode::Press => "нажатие",
            Mode::Repeat => "нажатие с автоповтором",
            Mode::Hold => "удержание",
        };
        let keys = def
            .default
            .iter()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(
            out,
            "| `{KEY_PREFIX}{}` | {} | {} | {} | {} | {} | {} |",
            def.id,
            def.label,
            def.section.title(),
            mode,
            def.origin.title(),
            keys,
            if def.live {
                "да"
            } else {
                "заложено, нет"
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_consistent() {
        let mut ids: Vec<_> = ACTIONS.iter().map(|d| d.id).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len(), "имена действий уникальны");
        let mut names: Vec<_> = KEY_NAMES.to_vec();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "имена клавиш уникальны");
        for def in ACTIONS {
            for key in def.default {
                assert!(known_key(key).is_some(), "{}: клавиша {key}", def.id);
            }
        }
    }

    #[test]
    fn mac_equivalents_do_not_replace_function_keys_or_custom_bindings() {
        let mut keys = Keymap::defaults();
        for (id, name, title) in [
            ("quick_save", "F5", "Cmd+Shift+S"),
            ("quick_load", "F9", "Cmd+Shift+L"),
            ("helper_hint", "F1", "Cmd+/"),
        ] {
            assert_eq!(keys.keys(id), [name]);
            let def = find(id).unwrap();
            assert_eq!(keys.binding_title(def, false), name);
            assert_eq!(keys.binding_title(def, true), format!("{title} / {name}"));
            keys.set(id, &["F6"]);
            assert_eq!(keys.binding_title(def, true), "F6");
            keys.set(id, &[]);
            assert_eq!(keys.binding_title(def, true), "—");
        }
        assert_eq!(
            keys.binding_title(find("sort_inventory").unwrap(), true),
            "Cmd+S"
        );
    }

    #[test]
    fn defaults_have_no_conflicts() {
        assert_eq!(Keymap::defaults().conflicts(), Vec::new());
    }

    #[test]
    fn defaults_write_an_empty_file() {
        assert_eq!(Keymap::defaults().serialize(), "");
    }

    #[test]
    fn overrides_round_trip_and_foreign_lines_survive() {
        let mut keymap =
            Keymap::parse("future.key \"keep\"\r\nport.key.run \"KeyU\"\r\nport.key.menu \"\"\r\n");
        assert_eq!(keymap.keys("run"), ["KeyU"]);
        assert!(
            keymap.keys("menu").is_empty(),
            "пустая строка — без клавиши"
        );
        assert_eq!(keymap.keys("journal"), ["KeyJ"]);
        keymap.set("reload", &["KeyE", "KeyE", "NoSuchKey", "F2"]);
        assert_eq!(keymap.keys("reload"), ["KeyE", "F2"]);
        let again = Keymap::parse(&keymap.serialize());
        assert_eq!(again, keymap);
        assert!(again.serialize().contains("future.key \"keep\"\r\n"));
        assert!(again.serialize().contains("port.key.run \"KeyU\"\r\n"));
    }

    #[test]
    fn a_typo_does_not_take_the_control_away() {
        let keymap = Keymap::parse("port.key.run \"KeyRR\"\r\n");
        assert_eq!(
            keymap.keys("run"),
            ["KeyR"],
            "ни одного знакомого имени — умолчание"
        );
    }

    #[test]
    fn two_actions_on_one_key_are_reported() {
        let mut keymap = Keymap::defaults();
        keymap.set("run", &["KeyS"]);
        let conflicts = keymap.conflicts();
        assert_eq!(
            conflicts,
            vec![Conflict {
                ctrl: false,
                key: "KeyS",
                actions: vec!["run", "crouch"]
            }]
        );
        assert_eq!(keymap.conflicts_of("crouch"), vec![("KeyS", "run")]);
        keymap.reset("run");
        assert!(keymap.conflicts().is_empty());
    }

    /// Документ `docs/options-keys.md` включает этот раздел; сверка — тест `catalog_doc_is_in_sync`.
    #[test]
    fn markdown_lists_every_action() {
        let text = render_markdown();
        for def in ACTIONS {
            assert!(text.contains(&format!("`port.key.{}`", def.id)));
        }
    }
}
