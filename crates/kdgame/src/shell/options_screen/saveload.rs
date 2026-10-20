//! Панель сохранения и загрузки внутри экрана настроек (`OptionsScreen::SaveLoad`, vtable `0x688764`): восемь строк, выбор, поле имени, клавиши и двойной щелчок, стратегия записи/загрузки.
//!
//! Снято с оригинала (дизассемблер и псевдокод, сверенные по инструкциям там, где на них держится решение):
//!
//! * {ДИЗ} конструктор `sub_47D1A0`: восемь пар «имя» (`+84+4i`) / «время» (`+116+4i`), выбранная строка `+156 = 0`, поле правки `edit` (`+152`) спрятано, строки заполняет `sub_47DEA0`;
//! * {ДИЗ} клавиши — слот 34 `sub_47FC00`: массив ОТПУСКАНИЙ клавиатуры (`0x70DB88`, `sub_4F18E0` считает в `+268` события с `(dwData & 0x80) == 0`) — стрелки вверх/вниз (`a2[456]`/`a2[464]`) двигают выбор в `[0, 7]` без заворота, `Enter`/`Enter` цифрового блока (`a2[284]`/`a2[412]`) — «исполнить» стратегии (`vt[3]`), если поле правки не видно, а при видимом поле `Enter` уходит полю;
//! * {ДИЗ} мышь — слот 33 `sub_47FC90`: нажатие левой (`+20`, счётчик нажатий `CMouse+36`) → `vt[1]` стратегии, двойной щелчок (`+56`, `CMouse+72`) → `vt[2]`; колесо (`+16`) панель не читает, прокрутки нет — восемь строк влезают целиком;
//! * {ДИЗ} двойной щелчок рождает `CMouse` (`sub_4AD130`, `case 12`): два НАЖАТИЯ левой с разницей отметок DirectInput меньше `GetDoubleClickTime()` (`sub_4ACF00` → `CMouse+104`) и смещением не больше 2.0 по каждой оси; третий быстрый щелчок — снова одиночный (флаг `+108` гасится);
//! * {ДИЗ} поле правки `Edit` (слот 34 `sub_460BE0`): `Enter` — отдать текст родителю (`vt[12]` = `sub_47F4D0`), `Home`/`End`/`←`/`→` — каретка, `Backspace`/`Delete` — стереть, всё по ОТПУСКАНИЮ; набор — `sub_4BCC20` по массиву нажатий; `edit_insertmode 0` (`SaveLoad.txt`) — набор ЗАМЕНЯЕТ знак под кареткой (`sub_460870`), в конце строки — дописывает; знак принимается, пока каретка меньше `edit_length` (18) и строка влезает в поле по ширине;
//! * {ДИЗ} «исполнить» — `sub_47FA60` → `sub_47E850`: видимое поле сперва отдаёт текст строке; пустое имя или нетронутая строка быстрого слота (`------------------`) — молчаливый отказ.
//!
//! Две стратегии (`sub_4809B0`): ЗАПИСЬ `SaveStrategy` (vtable `0x6889E4`) и ЗАГРУЗКА `LoadStrategy` (`0x6889FC`) — таблица в доке [`SaveLoadStrategy`].

use super::*;
use crate::logic::saves::DESCRIPTION_MAX_CHARS;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// `SaveLoad::setStrategy` (`sub_4809B0`): к какому действию панель готовит выбранную строку.
///
/// | событие | запись (`SaveStrategy`) | загрузка (`LoadStrategy`) |
/// |---|---|---|
/// | нажатие левой (`vt[1]`) | закрыть правку без записи текста, выбрать строку под курсором (`sub_47F670`) | выбрать строку под курсором (`sub_47F660`) |
/// | двойной щелчок (`vt[2]`) | выбрать строку под курсором; строки 2…7 — открыть правку (`sub_47F6E0`) | исполнить (`sub_47F6C0`) |
/// | `Enter` без правки (`vt[3]`) | строки 0/1 — исполнить, 2…7 — открыть правку (`sub_47F760`) | исполнить (`sub_47F6C0`) |
/// | стрелка (`vt[4]`) | закрыть правку без записи (`sub_47FA10`) | ничего (`nullsub_1`) |
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveLoadStrategy {
    /// `setStrategy(1)`: исполнение запишет сейв в выбранную строку.
    Save,
    /// `setStrategy(2)`: исполнение загрузит выбранную строку.
    Load,
}

/// Шаг строк списка. Снят с оригинала (`sub_47D1A0`): панель строит **восемь** пар виджетов и между строками зовёт `sub_4773C0` — сдвиг региона на `dy = (низ − верх) + 5`, то есть «высота строки 27px (лист `slot` 66,87,396,114) + 5px зазор» = **32px**.
pub(super) const SAVE_LOAD_ROW_GAP: i32 = 5;

/// Сколько строк у панели: {ДИЗ} цикл `sub_47D1A0` до `Value < 8`, предел стрелки вниз `cmp eax, 7` в `sub_47FC00`.
pub(super) const SAVE_LOAD_ROWS: usize = 8;

/// Сколько строк сверху — быстрые: {ДИЗ} `sub_47F760`/`sub_47E850` сравнивают выбор с `1` (`<= 1`), `sub_47DEA0` — `v66 <= 1`. F5 пишет в одну из них (`saves::quick_save_target`).
pub(super) const QUICK_ROWS: usize = 2;

/// Имя пустой быстрой строки: {ДИЗ} `off_6F2C90` → `0x6882E0` = восемнадцать дефисов. Пустая обычная строка — пустая (`unk_6820FC`).
pub const EMPTY_QUICK_ROW: &str = "------------------";

/// Цвет имени САМОГО СВЕЖЕГО сейва. {ДИЗ} `sub_47DEA0`: `sub_47EAC0` перебирает `save0…save7`, берёт файл с наибольшим `time_write` (строгое `>` — при равенстве побеждает меньший номер; файл короче `0x12` байт не считается) и сравнивает путь; совпал — имя строки красится `13039326` = `0xC6F6DE`, иначе цветом по умолчанию.
pub(super) const SAVE_LOAD_NEWEST_COLOR: u32 = 0x00C6_F6DE;

/// Цвет строк по умолчанию: {ДИЗ} `0x47D35A push 0x69B1AF; push 0x687DD8 ("msg_s"); call [eax+0xA0]` — `Text::setFont(name, color)` (`sub_487050` пишет `+120`/`+132`, слот 46 `sub_4607D0` отдаёт `+132`) для имени и времени каждой строки.
pub(super) const SAVE_LOAD_ROW_COLOR: u32 = crate::shell::video_menu::ROW_COLOR;

/// Гарнитура строк: {ДИЗ} та же `setFont` `0x47D361` — `"msg_s"`. Поле правки рисуется своей гарниторой из таблицы (`edit_font msg_b`).
pub(super) const SAVE_LOAD_ROW_FACE: &str = "msg_s";

/// Цвет сообщения об отказе загрузки (нечитаемый файл) — своё сообщение порта, у оригинала его нет **{ВЫВ ПОРТА}**; цвет взят цветом «свежего» сейва, чтобы не вводить ещё один.
pub(super) const SAVE_LOAD_ERROR_COLOR: u32 = SAVE_LOAD_NEWEST_COLOR;

/// Окно двойного щелчка. {ДИЗ} `sub_4ACF00`: `CMouse+104 = GetDoubleClickTime()` — системная величина Windows. {ВЫВ} у порта системного вызова нет (Mac/Linux); берётся значение Windows по умолчанию, 500 мс.
pub const DOUBLE_CLICK_TIME: Duration = Duration::from_millis(500);

/// Допуск сдвига между щелчками двойного: {ДИЗ} `sub_4AD130` `fabs(dx) <= 2.0 && fabs(dy) <= 2.0` (`0x4AD130`, `case 12`), в пикселях курсора.
pub(super) const DOUBLE_CLICK_SLOP: i32 = 2;

/// ≙ кусок `CMouse` (`+108` флаг «взведён», `+112` отметка, `+116/+120` место): различает одиночное нажатие и второе нажатие двойного щелчка.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct DoubleClick {
    last: Option<(Instant, i32, i32)>,
    armed: bool,
}

impl DoubleClick {
    /// Одно нажатие левой кнопки. `true` — это второе нажатие двойного щелчка ({ДИЗ} `sub_4AD130` `case 12`: интервал строго меньше окна, сдвиг не больше допуска, флаг взведён; двойной гасит флаг, одиночный взводит).
    pub(super) fn press(&mut self, at: Instant, x: i32, y: i32) -> bool {
        let double = self.armed
            && self.last.is_some_and(|(then, lx, ly)| {
                at.saturating_duration_since(then) < DOUBLE_CLICK_TIME
                    && (x - lx).abs() <= DOUBLE_CLICK_SLOP
                    && (y - ly).abs() <= DOUBLE_CLICK_SLOP
            });
        self.armed = !double;
        self.last = Some((at, x, y));
        double
    }
}

/// Поле правки имени (`edit`, `+152`), пока оно ВИДНО: какая строка, текст и каретка.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EditField {
    /// ≙ `SaveLoad+160` — строка, над которой поле стоит (`sub_47DD90`: `+160 := +156`).
    pub(super) row: usize,
    pub(super) text: Vec<char>,
    /// ≙ `caret+68`. {ДИЗ} `sub_461600` (`setText`): каретка встаёт в НАЧАЛО (`min(0, edit_length)`).
    pub(super) caret: usize,
}

/// Что панель просит у диалога после события.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PanelEffect {
    /// Ничего не изменилось.
    None,
    /// Перерисовать.
    Redraw,
    /// Исполнить стратегию над выбранной строкой (≙ `OptionsScreen` слот 12 → `sub_47FA60`).
    Execute,
}

/// Состояние панели `SaveLoad` (`+104`, `sub_47D1A0`).
pub(super) struct SaveLoadPanel {
    /// ≙ `+164`/`+168`.
    pub(super) strategy: SaveLoadStrategy,
    /// Строки слотов, перечитанные хостом ([`OptionsScreenView::refresh_save_slots`]).
    pub(super) rows: Vec<SlotRow>,
    /// ≙ тексты «имя» `+84+4i` — то, что строка ПОКАЗЫВАЕТ и что станет описанием сейва (`sub_47E850` берёт текст строки).
    pub(super) names: Vec<String>,
    /// Номер строки с самым свежим сейвом ([`SAVE_LOAD_NEWEST_COLOR`]).
    pub(super) newest: Option<usize>,
    /// ≙ `+156`. {ДИЗ} конструктор пишет `0`: при открытии выбрана верхняя строка.
    pub(super) selected: usize,
    /// Видимое поле правки (`edit` + `+160`).
    pub(super) edit: Option<EditField>,
    /// ≙ `SaveStrategy+8`: «стратегия записи открыла правку». Живёт ОТДЕЛЬНО от видимости поля: {ДИЗ} `sub_47F4D0` (Enter в поле) прячет поле, но флаг не трогает, и следующий `Enter` (`sub_47F760`) молчит, пока щелчок или стрелка его не сбросят.
    pub(super) editing: bool,
    /// Отказ последней загрузки (нечитаемый файл) — сообщение порта, у оригинала нет **{ВЫВ ПОРТА}**.
    pub(super) error: Option<String>,
    /// Прямоугольники строк в координатах окна.
    pub(super) row_rects: Vec<Rect>,
    /// Размер листа `SaveLoad.txt` (362×288): мышь доходит до панели, только когда курсор над ним ({ДИЗ} `sub_4BB100` ищет ребёнка под курсором).
    pub(super) sheet_size: (i32, i32),
    /// ≙ `str_res` `os_quicksave` — имя быстрых строк в стратегии записи ({ДИЗ} `sub_4809B0(1)`).
    pub(super) quick_label: String,
    /// Ширина поля правки (`edit` 66..396 = 330px): знак не влезает — не принимается ({ДИЗ} `sub_460BE0`).
    pub(super) edit_width: i32,
}

impl SaveLoadPanel {
    pub(super) fn new(
        strategy: SaveLoadStrategy,
        row_rects: Vec<Rect>,
        sheet_size: (i32, i32),
        quick_label: String,
        edit_width: i32,
    ) -> Self {
        let mut panel = Self {
            strategy,
            rows: Vec::new(),
            names: vec![String::new(); SAVE_LOAD_ROWS],
            newest: None,
            selected: 0,
            edit: None,
            editing: false,
            error: None,
            row_rects,
            sheet_size,
            quick_label,
            edit_width,
        };
        panel.fill(Vec::new());
        panel.set_strategy(strategy);
        panel
    }

    /// ≙ `sub_47DEA0`: имена и время из файлов. Пустая строка: 0/1 — [`EMPTY_QUICK_ROW`], 2…7 — пусто.
    pub(super) fn fill(&mut self, rows: Vec<SlotRow>) {
        self.names = (0..SAVE_LOAD_ROWS)
            .map(|index| match rows.get(index) {
                Some(row) if row.occupied => row.caption.clone(),
                _ if index < QUICK_ROWS => EMPTY_QUICK_ROW.to_owned(),
                _ => String::new(),
            })
            .collect();
        self.newest = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.occupied && row.modified.is_some())
            .fold(
                None::<(usize, std::time::SystemTime)>,
                |best, (index, row)| {
                    let time = row.modified.unwrap_or(std::time::UNIX_EPOCH);
                    match best {
                        // Строгое `>`: при равенстве остаётся меньший номер.
                        Some((_, best_time)) if time <= best_time => best,
                        _ => Some((index, time)),
                    }
                },
            )
            .map(|(index, _)| index);
        self.rows = rows;
    }

    /// ≙ `sub_4809B0`: сменить стратегию. Запись подписывает быстрые строки `os_quicksave` (даже занятые); загрузка ставит дефисы быстрым строкам без файла (`+116+4i` пуст).
    pub(super) fn set_strategy(&mut self, strategy: SaveLoadStrategy) {
        self.strategy = strategy;
        self.editing = false;
        for index in 0..QUICK_ROWS {
            match strategy {
                SaveLoadStrategy::Save => self.names[index] = self.quick_label.clone(),
                // {ДИЗ} оригинал проверяет пустое время строки (файла нет или он короче `0x12` байт); у порта нечитаемый файл — занятый слот без времени, и он остаётся строкой с причиной отказа, чтобы `ok` дошёл до сообщения **{ВЫВ ПОРТА}**.
                SaveLoadStrategy::Load => {
                    if !self.rows.get(index).is_some_and(|row| row.occupied) {
                        self.names[index] = EMPTY_QUICK_ROW.to_owned();
                    }
                }
            }
        }
    }

    /// Время записи строки (правая колонка): пусто — слота нет.
    pub(super) fn stamp(&self, index: usize) -> &str {
        self.rows
            .get(index)
            .filter(|row| row.occupied)
            .map_or("", |row| row.stamp.as_str())
    }

    /// Строка под точкой (все восемь строк живые, пустые тоже: {ДИЗ} `sub_480D30` перебирает восемь текстов «имя» без проверки содержимого).
    pub(super) fn hit_row(&self, x: i32, y: i32) -> Option<usize> {
        self.row_rects.iter().position(|rect| rect.contains(x, y))
    }

    /// Курсор над листом панели.
    pub(super) fn contains(&self, origin: (i32, i32), x: i32, y: i32) -> bool {
        Rect::new(
            origin.0,
            origin.1,
            origin.0 + self.sheet_size.0,
            origin.1 + self.sheet_size.1,
        )
        .contains(x, y)
    }

    /// ≙ `sub_480D30`: выбрать строку под курсором; мимо строк — выбор прежний.
    fn select_under(&mut self, x: i32, y: i32) {
        if let Some(index) = self.hit_row(x, y) {
            self.selected = index;
            self.error = None;
        }
    }

    /// ≙ `sub_47DD90(1)`: поле правки встаёт на выбранную строку с её текущим именем, каретка в начале.
    pub(super) fn open_edit(&mut self) {
        self.edit = Some(EditField {
            row: self.selected,
            text: self.names[self.selected].chars().collect(),
            caret: 0,
        });
    }

    /// ≙ `sub_47DD90(0)` и одноимённые хвосты `sub_47F670`/`sub_47FA10`/`sub_47EFE0`: поле спрятано, строка показывает прежнее имя — набранное пропадает.
    pub(super) fn close_edit(&mut self) {
        self.edit = None;
    }

    /// ≙ `sub_47F4D0`/`sub_47E850`: видимое поле отдаёт текст строке и прячется.
    fn commit_edit(&mut self) {
        if let Some(edit) = self.edit.take() {
            self.names[edit.row] = edit.text.into_iter().collect();
        }
    }

    /// Нажатие левой над панелью: ≙ `vt[1]` стратегии, затем, если это второе нажатие двойного щелчка, `vt[2]`.
    pub(super) fn on_press(&mut self, x: i32, y: i32, double: bool) -> PanelEffect {
        match self.strategy {
            SaveLoadStrategy::Save => {
                // `sub_47F670`
                if self.editing {
                    self.close_edit();
                    self.editing = false;
                }
                self.select_under(x, y);
            }
            // `sub_47F660`
            SaveLoadStrategy::Load => self.select_under(x, y),
        }
        if !double {
            return PanelEffect::Redraw;
        }
        match self.strategy {
            // `sub_47F6E0`
            SaveLoadStrategy::Save => {
                if self.editing {
                    self.close_edit();
                    self.open_edit();
                } else {
                    self.select_under(x, y);
                    if self.selected >= QUICK_ROWS {
                        self.open_edit();
                        self.editing = true;
                    }
                }
                PanelEffect::Redraw
            }
            // `sub_47F6C0`
            SaveLoadStrategy::Load => PanelEffect::Execute,
        }
    }

    /// Отпущенная клавиша — ≙ `sub_47FC00`, а за ним, если панель отдала клавишу, поле правки (`sub_460BE0`).
    pub(super) fn on_key_release(&mut self, code: KeyCode) -> PanelEffect {
        match code {
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                let next = match code {
                    KeyCode::ArrowUp => self.selected.checked_sub(1),
                    _ => (self.selected + 1 < SAVE_LOAD_ROWS).then_some(self.selected + 1),
                };
                // На краю — клавиша съедена, ничего не происходит (`return 0` до `vt[4]`).
                let Some(next) = next else {
                    return PanelEffect::None;
                };
                self.selected = next;
                self.error = None;
                // `vt[4]`: запись закрывает правку без записи текста.
                if self.strategy == SaveLoadStrategy::Save && self.editing {
                    self.close_edit();
                    self.editing = false;
                }
                PanelEffect::Redraw
            }
            KeyCode::Enter | KeyCode::NumpadEnter if self.edit.is_none() => match self.strategy {
                // `sub_47F760`
                SaveLoadStrategy::Save => {
                    if self.editing {
                        return PanelEffect::None;
                    }
                    if self.selected < QUICK_ROWS {
                        if self.names[self.selected].is_empty() {
                            PanelEffect::None
                        } else {
                            PanelEffect::Execute
                        }
                    } else {
                        self.open_edit();
                        self.editing = true;
                        PanelEffect::Redraw
                    }
                }
                SaveLoadStrategy::Load => PanelEffect::Execute,
            },
            _ => self.edit_key(code),
        }
    }

    /// Клавиши поля правки (`sub_460BE0`), только пока оно видно.
    fn edit_key(&mut self, code: KeyCode) -> PanelEffect {
        let Some(edit) = self.edit.as_mut() else {
            return PanelEffect::None;
        };
        let len = edit.text.len();
        match code {
            // Поле отдаёт текст родителю: `sub_47F4D0` — записать в строку, спрятать поле, и при непустом имени выбранной строки исполнить.
            KeyCode::Enter | KeyCode::NumpadEnter => {
                self.commit_edit();
                if self.names[self.selected].is_empty() {
                    PanelEffect::Redraw
                } else {
                    PanelEffect::Execute
                }
            }
            KeyCode::Home => {
                edit.caret = 0;
                PanelEffect::Redraw
            }
            KeyCode::End => {
                edit.caret = len.min(DESCRIPTION_MAX_CHARS);
                PanelEffect::Redraw
            }
            KeyCode::ArrowLeft if edit.caret > 0 => {
                edit.caret -= 1;
                PanelEffect::Redraw
            }
            KeyCode::ArrowRight if edit.caret < len && edit.caret < DESCRIPTION_MAX_CHARS => {
                edit.caret += 1;
                PanelEffect::Redraw
            }
            KeyCode::Backspace if edit.caret > 0 => {
                edit.caret -= 1;
                edit.text.remove(edit.caret);
                PanelEffect::Redraw
            }
            KeyCode::Delete if edit.caret < len => {
                edit.text.remove(edit.caret);
                PanelEffect::Redraw
            }
            _ => PanelEffect::None,
        }
    }

    /// Набор знака в видимое поле (`sub_4BCC20` → `sub_460870`, режим замены). `width` — ширина строки в пикселях гарнитуры поля (`None` — гарнитуры нет, предел только по каретке).
    pub(super) fn type_char(&mut self, symbol: char, width: impl Fn(&str) -> Option<i32>) -> bool {
        let edit_width = self.edit_width;
        let Some(edit) = self.edit.as_mut() else {
            return false;
        };
        if edit.caret >= DESCRIPTION_MAX_CHARS {
            return false;
        }
        let mut next = edit.text.clone();
        if edit.caret < next.len() {
            next[edit.caret] = symbol;
        } else {
            next.push(symbol);
        }
        // {ДИЗ} `sub_460BE0`: ширина строки после набора (замена вычитает заменяемый знак) плюс ширина каретки меньше ширины поля. Каретку порт рисует знаком `_`.
        let text: String = next.iter().collect();
        if let (Some(text_w), Some(caret_w)) = (width(&text), width("_")) {
            if text_w + caret_w >= edit_width {
                return false;
            }
        }
        edit.text = next;
        edit.caret += 1;
        true
    }

    /// ≙ `sub_47E850`: видимое поле отдаёт текст, затем проверка имени. `Some(имя)` — исполнять; `None` — молчаливый отказ (пустое имя или нетронутая быстрая строка).
    pub(super) fn prepare_execute(&mut self) -> Option<String> {
        self.commit_edit();
        let name = self.names[self.selected].clone();
        if name.is_empty() {
            return None;
        }
        if self.selected < QUICK_ROWS && name == EMPTY_QUICK_ROW {
            return None;
        }
        Some(name)
    }
}

impl OptionsScreenView {
    /// Шов хоста: строки слотов, перечитанные из каталога сейвов, — как их показывает свежий экран (≙ конструктор `sub_47D1A0` → `sub_47DEA0`, затем `setStrategy` текущей стратегии). Поле правки закрывается, выбор остаётся.
    #[doc(hidden)]
    pub fn refresh_save_slots(&mut self, rows: Vec<SlotRow>) {
        let strategy = self.save_load.strategy;
        self.save_load.close_edit();
        self.save_load.fill(rows);
        self.save_load.set_strategy(strategy);
    }

    /// ≙ «нет» вопроса `mm_resaving`: `sub_47FA60` зовёт ТОЛЬКО `sub_47DEA0` — строки перечитаны, а подпись `os_quicksave` быстрым строкам НЕ возвращается (её ставит лишь `setStrategy`).
    #[doc(hidden)]
    pub fn refill_save_slots(&mut self, rows: Vec<SlotRow>) {
        self.save_load.close_edit();
        self.save_load.fill(rows);
    }

    /// Шов headless-прогона: отказ последней операции на панели (`None` — панель чиста).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn saveload_error(&self) -> Option<&str> {
        self.save_load.error.as_deref()
    }

    /// Шов хоста: показать на панели отказ загрузки (нечитаемый файл); щелчок по строке и стрелка снимают.
    #[doc(hidden)]
    pub fn set_saveload_error(&mut self, error: impl Into<String>) {
        self.save_load.error = Some(error.into());
    }

    /// Описание сейва для записи из панели: имя выбранной строки, если панель в стратегии записи ({ДИЗ} `sub_47E850` кладёт текст строки во второй выход, `sub_47FA60` — в запрос записи). `None` — панель не пишет.
    #[must_use]
    pub fn save_name(&self) -> Option<&str> {
        (self.save_load.strategy == SaveLoadStrategy::Save)
            .then(|| self.save_load.names[self.save_load.selected].as_str())
    }

    /// Шов headless-прогона: выбранная строка панели.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn selected_save_row(&self) -> usize {
        self.save_load.selected
    }

    /// Шов headless-прогона: текст и каретка видимого поля правки (`None` — поле спрятано).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn save_edit(&self) -> Option<(String, usize)> {
        self.save_load
            .edit
            .as_ref()
            .map(|edit| (edit.text.iter().collect(), edit.caret))
    }

    /// Шов headless-прогона: что показывает строка панели (имя слева).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn save_row_name(&self, index: usize) -> Option<&str> {
        self.save_load.names.get(index).map(String::as_str)
    }

    /// Набор знаков в поле имени (`UiEvent::Text`): управляющие знаки отбрасываются; без видимого поля знаки глотаются. `true` — текст изменился.
    pub fn type_save_name(&mut self, text: &str) -> bool {
        if self.active != Panel::SaveLoad {
            return false;
        }
        let font = self
            .save_load_resources
            .font(&self.save_load_face)
            .map(Arc::clone);
        let width = |line: &str| font.as_ref().map(|font| font.font.measure(line));
        let mut changed = false;
        for symbol in text.chars().filter(|symbol| !symbol.is_control()) {
            changed |= self.save_load.type_char(symbol, width);
        }
        changed
    }

    /// Шов headless-прогона: абсолютный прямоугольник строки слота при окне `width × height`.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn slot_row_rect(&mut self, index: usize, width: i32, height: i32) -> Option<[i32; 4]> {
        self.layout(width, height);
        let rect = *self.save_load.row_rects.get(index)?;
        Some([rect.l, rect.t, rect.r, rect.b])
    }

    /// Панель `SaveLoad` как интерфейсные квады — общая эмиссия обеих дорог рисования: подложка, маркер на выбранной строке, имена и время, поле правки с кареткой, отказ загрузки.
    pub(super) fn render_save_load(&self, builder: &mut UiBuilder<'_>, clip: [i32; 4]) {
        let (x, y) = self.save_load_origin;
        builder.picture(&self.save_load_backdrop_logical, x, y, clip);
        // Маркер: {ДИЗ} `sub_4815A0` ставит `selection` в прямоугольник имени выбранной строки, раздвинутый на `-5`/`+3` — то есть ровно в строку `slot`. Выбор есть всегда (конструктор пишет `+156 = 0`).
        if let Some(rect) = self.save_load.row_rects.get(self.save_load.selected) {
            builder.picture(&self.save_load_selection_logical, rect.l, rect.t, clip);
        }
        for (index, rect) in self.save_load.row_rects.iter().enumerate() {
            // {ДИЗ} `sub_47D1A0`: регион имени и времени — строка `slot`, сжатая на `+5` слева и `-3` справа; имя `vcenter|left` (`setAlign(8)`), время `vcenter|right` (`setAlign(10)`).
            let (left, top, right, bottom) = (rect.l + 5, rect.t, rect.r - 3, rect.b);
            let stamp = self.save_load.stamp(index);
            if let Some(edit) = self
                .save_load
                .edit
                .as_ref()
                .filter(|edit| edit.row == index)
            {
                // Видимое поле прячет имя и время строки (`sub_47DD90(1)`: `setVisible(0)` обоим) и стоит на месте имени.
                let text: String = edit.text.iter().collect();
                builder.text_in_box(
                    &self.save_load_face,
                    &text,
                    [left, top, right, bottom],
                    crate::model::text::HAlign::Left,
                    crate::model::text::VAlign::VCenter,
                    self.save_load_color,
                    clip,
                );
                let prefix: String = edit.text.iter().take(edit.caret).collect();
                let shift = self
                    .save_load_resources
                    .font(&self.save_load_face)
                    .map_or(0, |font| font.font.measure(&prefix));
                builder.text_in_box(
                    &self.save_load_face,
                    "_",
                    [left + shift, top, right, bottom],
                    crate::model::text::HAlign::Left,
                    crate::model::text::VAlign::VCenter,
                    self.save_load_color,
                    clip,
                );
                continue;
            }
            let name_color = if self.save_load.newest == Some(index) {
                SAVE_LOAD_NEWEST_COLOR
            } else {
                SAVE_LOAD_ROW_COLOR
            };
            builder.text_in_box(
                SAVE_LOAD_ROW_FACE,
                &self.save_load.names[index],
                [left, top, right, bottom],
                crate::model::text::HAlign::Left,
                crate::model::text::VAlign::VCenter,
                text_color(name_color),
                clip,
            );
            if !stamp.is_empty() {
                builder.text_in_box(
                    SAVE_LOAD_ROW_FACE,
                    stamp,
                    [left, top, right, bottom],
                    crate::model::text::HAlign::Right,
                    crate::model::text::VAlign::VCenter,
                    text_color(SAVE_LOAD_ROW_COLOR),
                    clip,
                );
            }
        }
        // Отказ загрузки — под списком (сообщение порта).
        if let Some(error) = &self.save_load.error {
            if let Some(last) = self.save_load.row_rects.last() {
                builder.line(
                    SAVE_LOAD_ROW_FACE,
                    error,
                    last.l + 5,
                    last.b + 8,
                    text_color(SAVE_LOAD_ERROR_COLOR),
                    clip,
                );
            }
        }
    }

    /// Та же эмиссия на CPU-хосте: кадр [`UiBuilder`] блитится в холст — тем же ходом, каким вопрос выхода собирает свой кадр (`QuestionBox::composite`; тот приватный, дубликат ~30 строк повторён намеренно).
    pub(super) fn render_save_load_cpu(&self, canvas: &mut Canvas) {
        let clip = [0, 0, canvas.w as i32, canvas.h as i32];
        let mut builder = UiBuilder::new(&self.save_load_resources);
        self.render_save_load(&mut builder, clip);
        let frame = builder.finish();
        for quad in frame.quads {
            let Some(texture) = frame.textures.get(quad.texture) else {
                continue;
            };
            let (source_w, source_h) = (texture.image.width as i32, texture.image.height as i32);
            let rgba = texture.image.rgba.as_slice();
            let [left, top, right, bottom] = quad.dst;
            for y in top.max(0)..bottom.min(canvas.h as i32) {
                for x in left.max(0)..right.min(canvas.w as i32) {
                    let (sx, sy) = (quad.src[0] + (x - left), quad.src[1] + (y - top));
                    if sx < 0 || sy < 0 || sx >= source_w || sy >= source_h {
                        continue;
                    }
                    let offset = ((sy * source_w + sx) * 4) as usize;
                    let source = match quad.blend {
                        UiBlend::Picture => {
                            let (b, g, r, a) = (
                                rgba[offset] as u32,
                                rgba[offset + 1] as u32,
                                rgba[offset + 2] as u32,
                                rgba[offset + 3] as u32,
                            );
                            (a << 24) | (r << 16) | (g << 8) | b
                        }
                        UiBlend::Glyph => {
                            let coverage = crate::core::consts::byte_to_unit(rgba[offset]);
                            let channel = |value: f32| {
                                ((value * coverage) * crate::core::consts::BYTE_CHANNEL_MAX + 0.5)
                                    as u32
                            };
                            (channel(quad.color[3]) << 24)
                                | (channel(quad.color[0]) << 16)
                                | (channel(quad.color[1]) << 8)
                                | channel(quad.color[2])
                        }
                    };
                    let index = (y as u32 * canvas.w + x as u32) as usize;
                    canvas.px[index] = skin_ui::raster::over(source, canvas.px[index]);
                }
            }
        }
    }
}
