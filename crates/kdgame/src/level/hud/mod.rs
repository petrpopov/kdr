//! `GameScreen` как живой объект: указатели виджетов HUD, сеттеры живых данных, диспетчер кликов и
//! четыре вложенные панели.
//!
//! [`crate::logic::interface`] строит [`Screen`] из `Scripts/interface/GameScreen.txt` (разбор и
//! hit-test, виджетов не меняет); модуль — ctor `sub_461C70` и всё, что игра зовёт на построенном.
//!
//! # Оригинал по функциям
//!
//! | RVA | what | here |
//! |---|---|---|
//! | `0x461C70` | `GameScreen::GameScreen` — finds every widget by name, builds the six monitors, the message window and the vehicle monitor | [`Hud::new`] |
//! | `0x466550` | `setBodyState(int[5])` — four body parts plus a three-bit status mask | [`Hud::set_body_state`] |
//! | `0x571B50` | what FILLS that array, off the selected body's per-zone wound counters | [`body_state`] |
//! | `0x466610` | `setToggle(k, on)` — `hot[k]` visible ⇒ `base[k]->SetState(on)` | [`Hud::set_toggle`] |
//! | `0x4649D0` | `getToggle(k)` — `base[k]`'s current picture index | [`Hud::toggle`] |
//! | `0x464830` | `setButtonEnabled(k, on)` — `base[k]->SetState(on ? 0 : 2)`, `hot[k]->SetEnabled(on)` | [`Hud::set_button_enabled`] |
//! | `0x4647E0` | the same for the three REPEATABLE buttons at `+276/+280/+284` | [`Hud::set_repeat_enabled`] |
//! | `0x571D00` | the whole "a body got selected" refresh | [`Hud::sync`] |
//! | `0x56BEC0` / `0x567990` | the whole "nothing is selected" reset | [`Hud::sync`] |
//! | `0x466820` / `0x4666F0` | a monitor's `movepoints` / `health` text | [`Hud::set_monitor`] |
//! | `0x4669B0` | the whole per-monitor refresh | [`Hud::set_monitor`] |
//! | `0x466B30` | `weapon_icon` + `ammo_desc` | [`Hud::set_weapon`] |
//! | `0x4668F0` | the three per-mode shot prices and their colour | [`Hud::set_shot_costs`] |
//! | `0x4657B0` | `onStaticEvent` — which widget was clicked and what it means | [`Hud::on_static_event`] |
//! | `0x56DEE0` / `0x56DE20` | button index → action | [`HudAction`] |
//!
//! # Две поправки к `docs/audit/m8/recon-screens.md`
//!
//! 1. `sub_466610` зовёт `SetState` на `base[k]`, не на `hot[k]` (recon §2.3 читал наоборот):
//!    `0x46661A`/`0x46662F` `mov ecx,[esi+edi*8+0xa8]` — для ВИДИМОСТИ (`hot[k]`), `mov
//!   ecx,[esi+edi*8+0xa4]` — для `SetState` (`base[k]`). Шесть из четырнадцати `hot` имеют
//!    `static_states = 0`: по recon половина переключателей HUD была бы мертва;
//! 2. второй сеттер `sub_464830` — половина ENABLE: `base[k]->SetState(enabled ? 0 : 2)` и
//!    `hot[k]->SetEnabled(enabled)` (`0x464837..0x46485E`). Три вида кнопки: `static_image0` пусто
//!    (включена, `metal.tga`), `static_image1` зажжённая (`run.tga`), `static_image2` серая
//!    (`run_gray.tga`).
//!
//! # Состояния частей тела: счётчики ран, пороги
//!
//! `sub_571B50` читает `sub_515D60(person, zone) = *(person + 23 + zone)` (пять dword, как
//! [`crate::logic::treatment::StatPenalties`] `pool+23..+27`) и отображает по `cmp 1 / cmp 5 / cmp
//! 0xf` (`0x571BC8`, `0x571BD6`, `0x571BE6`):
//!
//! ```text
//! n <= 1  -> 1        6 <= n <= 15 -> 3
//! 2 <= n <= 5 -> 2    n > 15       -> 4
//! ```
//!
//! Состояния 4 НЕТ: `static_states` = `4`, колонки `static_image0..3`, `Static::SetState(4)` не
//! проходит собственную проверку границ, виджет остаётся как был (поведение оригинала). Зоны `1
//! head, 2 body, 3 hands, 4 legs` — [`crate::logic::hit_zone::zone_code`]; маска из
//! `sub_516DF0(person, damage_type)`: `2 -> bit 1 shock`, `4 -> bit 0 electric`, `6 -> bit 2 flame`
//! ([`crate::logic::items::DamageType`]).

use super::ui::{Rect, UiBuilder};
use crate::logic::interface::{Body, Link, Screen};
use crate::logic::screens::{set_static_state, set_visible};

/// Состояние виджета `journal`, в котором он играет `binks-kdr/sign.bik` (третья картинка строки).
pub const JOURNAL_SIGN_STATE: usize = 2;

/// {ВЫВ решение порта} Половинная картинка кнопки (YOLO «группа отряда»): ключ в кэше картинок и две картинки, из которых она собирается ([`crate::level::ui::diagonal_half`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HalfPicture {
    pub key: String,
    /// Картинка «включено» — верхний левый треугольник.
    pub on: String,
    /// Картинка «выключено» — нижний правый; пустая — прозрачный.
    pub off: String,
}

/// Ключ половинной картинки из картинок «включено» и «выключено». Не путь к файлу и без расширения: перепись картинок листа ([`super::ui::screen_assets`]) его не грузит с диска.
#[must_use]
pub fn half_picture_key(on: &str, off: &str) -> String {
    format!("kdr-half[{on}|{off}]")
}

/// Обратное к [`half_picture_key`]: `(on, off)`; `None` — обычная картинка.
#[must_use]
pub fn parse_half_picture_key(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix("kdr-half[")?
        .strip_suffix(']')?
        .split_once('|')
}

mod actions;
mod state;
#[cfg(test)]
mod tests;

pub use self::actions::*;
pub use self::state::*;

/// `GameScreen` и его панели. Четыре `.txt` — отдельные экраны и у оригинала: `sub_461C70` создаёт `MessageWindow` (`0x74` байт), шесть `PersonIconMgr::Monitor` (`0x6C`) и один `VehicleMonitor` (`0x48`), каждый — `Dialog` со своими 43 слотами.
pub struct Hud {
    pub screen: Screen,
    /// [`MONITORS`] (восемь) копий `PersonMonitor.txt` столбиком по левому краю.
    pub monitors: Vec<Screen>,
    /// Шесть копий `VehicleMonitor.txt` — пул `vm0..vm5` {ДИЗ 0x461E06..0x461E4F}, занятые первыми [`VEHICLE_MONITORS`] роботами списка взлома (`HackVehicleMgr`, [`HudState::vehicles`]). Пустой вектор — лист не читается, панелей и кликов по ним нет.
    pub vehicle_monitors: Vec<Screen>,
    /// `MessageWindow.txt`: виден, только пока есть что сказать (стрелка `message_control` оригинала появляется с ним). Лист СКОЛЬЗИТ: высота выдвижения (`Self::message_extent_px`) сдвигает лист ВНИЗ, верх остаётся прижатым к низу экрана и растёт вверх (`sub_467620`).
    pub message_window: Screen,
    /// `message_box` панели БЕЗ скольжения, прижатый к низу коробки: оригинал пере-регионирует текстбокс на каждом кадре анимации (`vtable+204` в `sub_467620`), а не скользит им с листом — строки остаются внизу видимой панели, пока фон едет вниз. Форма порта — второй лист из одного виджета: `message_box` на основном скрыт, а этот клон с вертикальным выравниванием `bottom` (прокрутка текстбокса к концу, `sub_464590` код `3`) рисуется без сдвига под той же обрезкой.
    pub message_text: Screen,
    /// Сколько из [`Self::monitors`] несут тело в этом кадре.
    live_monitors: usize,
    /// Сколько панелей [`Self::vehicle_monitors`] заняты строками взлома.
    live_vehicle_monitors: usize,
    /// Поднято ли окно сообщений.
    message_visible: bool,
    /// Насколько выдвинута панель — `HudState::message_extent_px`, видимая высота листа.
    message_extent_px: i32,
    /// Размер устройства, который [`Self::layout`] видел последним; по нему размещаются панели.
    size: (i32, i32),
    /// Флаг мигающей лампы `levelup` n-й панели ≙ байт `PersonMonitor+84` ({ПСК sub_4682A0}: ставится битом 2 слова статуса, гасится им же).
    levelup_lamp: Vec<bool>,
    /// Текущая фаза мигания (видима ли лампа) ≙ видимость виджета, которую переворачивает тик монитора.
    levelup_phase: Vec<bool>,
    /// Штамп последнего переворота ≙ `PersonMonitor+88` против глобального `dword_70D960` ({ПСК sub_467800}: переворот, когда прошло больше `0.5`).
    levelup_stamp: Vec<f32>,
    /// YOLO «Отряд больше шести»: свёрнуты ли столбики аватарок сверх первых [`MONITORS`] (клавиши `squad_columns_show` и `squad_columns_hide`). У оригинала столбик один, поле всегда `false`.
    columns_folded: bool,
}

/// Весь лист панели `230,215,630,480` — `265` px высоты в шипнутой логике 640×480. Прижатие под половину — зажим выдвижного ящика (`f21` выдвинут / `f22` убран) и его полшага; порт перезаписывает их в пикселях для скольжения и обрезки.
pub const MESSAGE_SHEET_HEIGHT: i32 = 265;

impl Hud {
    /// ≙ `GameScreen::GameScreen` (`sub_461C70`, `0x461C70`): берёт разобранные листы и подключает панели конструктора. Десять анонимных оверлейных виджетов (курсоры, слой перетаскивания) и два менеджера иконок не имеют строк `.txt` и не достижимы ничем, что порт запускает, — их нет, а не заглушки.
    #[must_use]
    pub fn new(
        screen: Screen,
        monitor: &Screen,
        mut message_window: Screen,
        vehicle_monitor: Option<&Screen>,
    ) -> Hud {
        // `message_box` панели не рисуется с листом (оригинал пере-регионирует текстбокс на каждом кадре, он стоит, пока фон скользит): прячем на листе и строим одновиджетный оверлей.
        let mut message_text = message_window.clone();
        message_text.widgets.clear();
        // Оверлей рисует ТОЛЬКО текст: подложка остаётся с скользящим листом, вторая копия закрасила бы скольжение.
        message_text.image = None;
        if let Some(widget) = message_window.widget_mut("message_box") {
            let mut overlay = widget.clone();
            if let Body::TextBox(text_box) = &mut overlay.body {
                // `sub_464590` пинит прокрутку текстбокса к концу при каждой записи — раскладка с якорем снизу и есть это для меньшего числа строк.
                text_box.style.align = crate::logic::interface::Align::parse("left|bottom");
            }
            message_text.widgets.push(overlay);
            widget.visible = false;
        }
        Hud {
            screen,
            monitors: (0..MONITORS).map(|_| monitor.clone()).collect(),
            // Пул `vm0..vm5` — шесть копий `VehicleMonitor.txt`; лист right_top (`485,0,639,66`), панели столбиком вниз от правого верхнего угла.
            vehicle_monitors: vehicle_monitor
                .map(|sheet| (0..VEHICLE_MONITORS).map(|_| sheet.clone()).collect())
                .unwrap_or_default(),
            message_window,
            message_text,
            live_monitors: 0,
            live_vehicle_monitors: 0,
            message_visible: false,
            message_extent_px: 0,
            levelup_lamp: vec![false; MONITORS],
            levelup_phase: vec![false; MONITORS],
            levelup_stamp: vec![0.0; MONITORS],
            columns_folded: false,
            size: (
                crate::logic::interface::BASE_WIDTH,
                crate::logic::interface::BASE_HEIGHT,
            ),
        }
    }

    /// ≙ `Dialog::ApplyAnchors` (слот 40, `sub_45CC10`) на `GameScreen` плюс размещение трёх вложенных панелей — всё, что зависит от ТЕКУЩЕГО видеорежима. Звать до [`Self::hit_test`] или [`Self::draw`]; нижний применитель инкрементален (первая инструкция «дельта нулевая — вернуться»), так что вызов каждый кадр бесплатен, а ресайз не пропустить.
    pub fn layout(&mut self, width: i32, height: i32) {
        crate::logic::screens::apply_anchors(&mut self.screen, width, height);
        self.size = (width, height);
    }

    /// Где верхний левый i-го монитора относительно листа панели — `i * (region.h + 2)` из `sub_463640`.
    /// {ДИЗ} Оригинал ставит все [`MONITORS`] панелей одним столбиком, нижние заходят на нижнюю часть HUD. {РЕШ порта} Столбик растёт, пока от низа последней панели до верха нижней левой части HUD (`metal`) остаётся не меньше одной панели ([`Self::monitor_rows`], по текущему размеру окна); следующие идут вторым, третьим... столбиком правее, с того же верха.
    #[must_use]
    pub fn monitor_offset(&self, index: usize) -> (i32, i32) {
        let (height, width) = self.monitor_size();
        let rows = self.monitor_rows();
        let (column, row) = (index / rows, index % rows);
        (
            column as i32 * (width + MONITOR_GAP),
            row as i32 * (height + MONITOR_GAP),
        )
    }

    /// `(высота, ширина)` листа одной панели бойца.
    fn monitor_size(&self) -> (i32, i32) {
        self.monitors.first().map_or((0, 0), |monitor| {
            let (left, _, right, _) = monitor.sheet.bounds();
            (monitor.sheet.height(), right - left)
        })
    }

    /// Сколько панелей помещается в столбик при текущем размере окна: низ последней не ближе одной панели к верху виджета `metal` (нижняя левая часть HUD, `left_bottom`, уже переякорена [`Self::layout`]). Не меньше одной; без `metal` или панелей — [`MONITORS`].
    #[must_use]
    pub fn monitor_rows(&self) -> usize {
        let (height, _) = self.monitor_size();
        let Some(monitor) = self.monitors.first() else {
            return MONITORS;
        };
        let Some(metal) = self.screen.widget("metal") else {
            return MONITORS;
        };
        if height <= 0 {
            return MONITORS;
        }
        let (width_px, height_px) = self.size;
        let (_, py) = Hud::panel_offset(Hud::panel_link(monitor), width_px, height_px);
        let top = py + monitor.sheet.bounds().1;
        let floor = metal.region.bounds().1;
        // низ последней = top + rows·(h + gap) − gap; до floor остаётся ≥ h.
        let rows = (floor - top - height + MONITOR_GAP) / (height + MONITOR_GAP);
        usize::try_from(rows).unwrap_or(0).max(1)
    }

    /// Сколько панелей пула сейчас можно показать и кликнуть: все занятые, а при свёрнутых столбиках — только первый.
    fn shown_monitors(&self) -> usize {
        if self.columns_folded {
            self.live_monitors.min(self.monitor_rows())
        } else {
            self.live_monitors
        }
    }

    /// YOLO «Отряд больше шести»: довести пул панелей до `capacity` (не меньше [`MONITORS`]), копируя лист. Звать до [`Self::sync`]; уменьшать пул нельзя, лишние панели просто не заняты.
    pub fn ensure_monitor_capacity(&mut self, capacity: usize) {
        let capacity = capacity.max(MONITORS);
        let Some(template) = self.monitors.first().cloned() else {
            return;
        };
        while self.monitors.len() < capacity {
            self.monitors.push(template.clone());
        }
        self.levelup_lamp.resize(self.monitors.len(), false);
        self.levelup_phase.resize(self.monitors.len(), false);
        self.levelup_stamp.resize(self.monitors.len(), 0.0);
    }

    /// Клавиши `squad_columns_show`/`squad_columns_hide`: свернуть или показать столбики сверх первого.
    pub fn set_columns_folded(&mut self, folded: bool) {
        self.columns_folded = folded;
    }

    /// Свёрнуты ли столбики сверх первого.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn columns_folded(&self) -> bool {
        self.columns_folded
    }

    /// Абсолютный `rect.top` первой СВОБОДНОЙ панели стопки мониторов — единственное, что `sub_468060` (`0x468060`) берёт у HUD, чтобы узнать, докуда вверх растёт колонка иконок врагов ([`crate::level::enemy_icons::EnemyGrid`]). Массив `GameScreen+0x58` — шесть пар `{Widget*, bool used}` с шагом 8, скан ищет первую со снятым флагом; у порта «занято» = `Self::live_monitors`. Когда заняты все шесть, отдаётся позиция сразу за последней (на шипнутых данных `348`, зажим `0x15e` = 350 её накрывает).
    #[must_use]
    pub fn free_panel_top(&self) -> i32 {
        let (width, height) = self.size;
        let link = self.monitors.first().map_or(Link::LeftTop, Hud::panel_link);
        let (_, py) = Hud::panel_offset(link, width, height);
        // Массив `GameScreen+0x58` — шесть пар (`VEHICLE_MONITORS`), не стопка бойцов: зажим прежний. Столбик оригинала один — шаг `i * (h + 2)` без раскладки порта по столбикам.
        let (height, _) = self.monitor_size();
        let sy = self.live_monitors.min(VEHICLE_MONITORS) as i32 * (height + MONITOR_GAP);
        let top = self
            .monitors
            .first()
            .map_or(0, |monitor| monitor.sheet.bounds().1);
        py + sy + top
    }

    /// Абсолютный правый край панели мониторов — от него `sub_4681A0` (`0x4681A0`) отмеряет `+50` до ряда иконок взламываемой техники ([`crate::level::enemy_icons::HackGrid`]).
    #[must_use]
    pub fn monitor_panel_right(&self) -> i32 {
        let (width, height) = self.size;
        let Some(monitor) = self.monitors.first() else {
            return 0;
        };
        let (px, _) = Hud::panel_offset(Hud::panel_link(monitor), width, height);
        px + monitor.sheet.bounds().2
    }

    /// Где вложенная панель ложится при этом размере окна: по тем же пяти угловым правилам `Dialog::ApplyAnchors` (`sub_45CC10`), что у виджета, по метке `link` её собственных строк — `PersonMonitor.txt` `left_top`, `MessageWindow.txt` `right_bottom`, `VehicleMonitor.txt` `right_top`.
    ///
    /// `{ДИЗ}` `sub_461C70` регистрирует каждую панель одним вызовом `sub_45CDC0(this, панель, код)` — `WeaponIcon` `2`, `MessageWindow` `4`, шесть `VehicleMonitor` `3` — а слот 40 (`sub_45CC10`) зовётся ТОЛЬКО на листе-хозяине (четыре прямых вызывающих в образе: `sub_461C70` и конструкторы трёх меню оболочки): вложенный лист двигается ЦЕЛИКОМ по одной метке, а его строки не переякориваются никогда. Метку `center` реализует [`crate::logic::screens::center_child_screen`].
    #[must_use]
    fn panel_offset(link: Link, width: i32, height: i32) -> (i32, i32) {
        let (dx, dy) = (
            width - crate::logic::interface::BASE_WIDTH,
            height - crate::logic::interface::BASE_HEIGHT,
        );
        match link {
            Link::None | Link::LeftTop => (0, 0),
            Link::LeftBottom => (0, dy),
            Link::RightTop => (dx, 0),
            Link::RightBottom => (dx, dy),
            Link::Center => (dx / 2, dy / 2),
        }
    }

    /// Якорь, с которым согласны все строки панели, иначе [`Link::LeftTop`].
    #[must_use]
    fn panel_link(screen: &Screen) -> Link {
        let mut link = Link::LeftTop;
        for widget in &screen.widgets {
            if widget.link != Link::None {
                link = widget.link;
                break;
            }
        }
        link
    }

    /// ≙ `Static::SetState` на виджете `GameScreen` по имени — форма всех сеттеров оригинала (`sub_48A730(this, "head")`, затем `sub_4BC060(state)`).
    fn set_state(&mut self, name: &str, state: usize) {
        if let Some(widget) = self.screen.widget_mut(name) {
            set_static_state(widget, state);
        }
    }

    /// Тот же `SetState` на виджете собственного листа `MessageWindow`: `sub_465BD0` зажигает левую колонку `message_scroll` панели через `sub_48A730(this, "message_scroll")` + `sub_4BC060(state)` на панели, не на `GameScreen`.
    fn set_message_state(&mut self, name: &str, state: usize) {
        if let Some(widget) = self.message_window.widget_mut(name) {
            set_static_state(widget, state);
        }
    }

    /// ≙ `GameScreen::setBodyState` (`sub_466550`, `0x466550`): четыре части тела, затем маска статуса по биту. `state[0..4]` — голова, тело, руки, ноги; `state[4]` — маска (`& 1` электро, `& 2` шок, `& 4` пламя). Состояние за числом картинок виджета отвергает [`crate::logic::screens::set_static_state`] — поэтому состояние `4` счётчика no-op (см. модуль).
    pub fn set_body_state(&mut self, state: [i32; 5]) {
        for (name, value) in ["head", "body", "hands", "legs"].into_iter().zip(state) {
            self.set_state(name, value.max(0) as usize);
        }
        let mask = state[4];
        self.set_state("electric", usize::from(mask & 1 != 0));
        self.set_state("shock", usize::from(mask & 2 != 0));
        self.set_state("flame", usize::from(mask & 4 != 0));
    }

    /// ≙ `GameScreen::setToggle` (`sub_466610`, `0x466610`): `hot[k]` виден ⇒ `base[k]->SetState(on)`; `SetState` идёт на `base[k]` (см. поправку в модуле).
    pub fn set_toggle(&mut self, button: usize, on: bool) {
        let Some(&(base, hot)) = BUTTONS.get(button) else {
            return;
        };
        if !self.screen.widget(hot).is_some_and(|widget| widget.visible) {
            return;
        }
        self.set_state(base, usize::from(on));
    }

    /// {ВЫВ решение порта} YOLO «группа отряда»: [`Self::set_toggle`] с третьим видом — половинной картинкой ([`ToggleLook::Half`]). Её у оригинала нет: состояние дописывается к картинкам `base[k]` при первом показе, ключом [`half_picture_key`] из картинок «включено» (`1`) и «выключено» (`0`); саму картинку собирает сцена ([`Self::half_pictures`], [`crate::level::ui::diagonal_half`]).
    pub fn set_toggle_look(&mut self, button: usize, look: ToggleLook) {
        if look != ToggleLook::Half {
            self.set_toggle(button, look == ToggleLook::On);
            return;
        }
        let Some(&(base, hot)) = BUTTONS.get(button) else {
            return;
        };
        if !self.screen.widget(hot).is_some_and(|widget| widget.visible) {
            return;
        }
        let Some(widget) = self.screen.widget_mut(base) else {
            return;
        };
        let Body::Static(art) = &mut widget.body else {
            return;
        };
        let (Some(off), Some(on)) = (art.images.first(), art.images.get(1)) else {
            return;
        };
        let key = half_picture_key(on, off);
        let state = match art.images.iter().position(|image| *image == key) {
            Some(state) => state,
            None => {
                art.images.push(key);
                art.images.len() - 1
            }
        };
        set_static_state(widget, state);
    }

    /// Половинные картинки, которые показывают кнопки сейчас: что сцене собрать в кэш картинок до рисования кадра.
    #[must_use]
    pub fn half_pictures(&self) -> Vec<HalfPicture> {
        BUTTONS
            .iter()
            .filter_map(|&(base, _)| match &self.screen.widget(base)?.body {
                Body::Static(art) => art.images.get(art.state).and_then(|key| {
                    let (on, off) = parse_half_picture_key(key)?;
                    Some(HalfPicture {
                        key: key.clone(),
                        on: on.to_owned(),
                        off: off.to_owned(),
                    })
                }),
                _ => None,
            })
            .collect()
    }

    /// ≙ `sub_4667B0(unread ? 2 : 0)` из тика игровой формы (`sub_569F30`): виджет `journal` — три состояния (`GameScreen.txt`: пусто / `sign.tga` / `binks-kdr/sign.bik`), значок-«мигалка» — состояние 2, погашен — 0. Состояние 1 ставит только `sub_56B2B0` (возврат из экрана) и перекрывается следующим тиком, порт его не держит.
    pub fn set_journal_sign(&mut self, unread: bool) {
        self.set_state("journal", if unread { JOURNAL_SIGN_STATE } else { 0 });
    }

    /// Логический путь ролика значка журнала: картинка состояния [`JOURNAL_SIGN_STATE`] виджета `journal` из `GameScreen.txt` (оригинал берёт ролик из колонки картинок строки, а не из кода). `None` — в таблице нет `.bik` в этом состоянии.
    #[must_use]
    pub fn journal_sign_clip(&self) -> Option<&str> {
        let widget = self.screen.widget("journal")?;
        match &widget.body {
            Body::Static(art) => art
                .images
                .get(JOURNAL_SIGN_STATE)
                .map(String::as_str)
                .filter(|path| path.to_ascii_lowercase().ends_with(".bik")),
            _ => None,
        }
    }

    /// Левый верхний угол и размер НАРИСОВАННОГО значка журнала, пока он мигает (состояние [`JOURNAL_SIGN_STATE`]); `None` — не мигает или виден не весь HUD.
    #[must_use]
    pub fn journal_sign_region(&self) -> Option<super::ui::Rect> {
        let widget = self.screen.widget("journal")?;
        match &widget.body {
            Body::Static(art) if art.state == JOURNAL_SIGN_STATE && widget.visible => {
                let (left, top, right, bottom) = widget.region.bounds();
                Some([left, top, right, bottom])
            }
            _ => None,
        }
    }

    /// ≙ `GameScreen::getToggle` (`sub_4649D0`, `0x4649D0`): текущий индекс картинки `base[k]` прямо из `+76` `Static`.
    #[must_use]
    pub fn toggle(&self, button: usize) -> usize {
        let Some(&(base, _)) = BUTTONS.get(button) else {
            return 0;
        };
        match self.screen.widget(base).map(|widget| &widget.body) {
            Some(Body::Static(art)) => art.state,
            _ => 0,
        }
    }

    /// ≙ `sub_464830` (`0x464830`): `base[k]->SetState(on ? 0 : 2)` и `hot[k]->SetEnabled(on)`. Состояние `0` — ПУСТАЯ колонка шипнутых данных намеренно: включённая неактивная кнопка показывает гравировку `metal.tga` и ничего своего.
    pub fn set_button_enabled(&mut self, button: usize, on: bool) {
        let Some(&(base, hot)) = BUTTONS.get(button) else {
            return;
        };
        self.set_state(base, if on { 0 } else { 2 });
        if let Some(widget) = self.screen.widget_mut(hot) {
            widget.enabled = on;
        }
    }

    /// ≙ `sub_4647E0` (`0x4647E0`): те же две записи для одной из трёх повторяемых кнопок, которые конструктор держит в отдельном блоке `+276 + 4j`, а не в парах.
    pub fn set_repeat_enabled(&mut self, repeat: usize, on: bool) {
        let Some(&name) = REPEATS.get(repeat) else {
            return;
        };
        self.set_state(name, if on { 0 } else { 2 });
        if let Some(widget) = self.screen.widget_mut(name) {
            widget.enabled = on;
        }
    }

    /// ≙ `GameScreen::setWeapon` (`sub_466B30`, `0x466B30`). С предметом в руке картинка иконки — `"pictures/interface/inventory/" + stem + ".tga"`, а регион виджета сжимается до размера картинки, ЦЕНТРИРОВАННОЙ в авторской коробке (`v24 = x + (right - w - x) / 2`, `sub_4BA8C0`). С `nullptr` (руки пусты) иконка скрыта, `ammo_desc` = `byte_6820FC` (общая пустая строка движка). Центровка требует размера картинки, известного только стороне рисования ([`Self::draw`]); здесь записываются картинка и текст.
    pub fn set_weapon(&mut self, stem: Option<&str>, ammo: &str) {
        let picture = stem.map(|stem| format!("{ICON_PREFIX}{stem}.tga"));
        if let Some(widget) = self.screen.widget_mut("weapon_icon") {
            set_visible(widget, picture.is_some());
            widget.image = picture;
        }
        if let Some(widget) = self.screen.widget_mut("ammo_desc") {
            if let Body::Text(style) = &mut widget.body {
                style.text = ammo.to_owned();
            }
        }
    }

    /// ≙ `sub_4668F0` (`0x4668F0`): три цены по режимам, каждая цветом, выбранным `sub_55E4B0`.
    pub fn set_shot_costs(&mut self, costs: [(String, u32); 3]) {
        for (name, (text, color)) in SHOT_COST_WIDGETS.into_iter().zip(costs) {
            if let Some(widget) = self.screen.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    style.text = text;
                    style.color = color;
                }
            }
        }
    }

    /// ≙ `sub_4669B0` (`0x4669B0`) + `sub_466820` + `sub_4666F0`: видимость одного монитора персонажа, две пары чисел и состояние портрета. (`set_static_state(widget, usize::from(row.selected))` на `icon` было гарантированным no-op: у `icon` в `PersonMonitor.txt` ноль картинок, «выбран» рисуется иначе.)
    ///
    /// `in_combat` — кеш `byte [ebp-0xd]` из `sub_4682A0`: вне боя ОБА поля очков действия показывают [`MP_MASKED`], а не число; здоровье режима не знает. Параметр, а не поле [`MonitorRow`]: у оригинала режим опрашивается один раз на весь проход обновления. `clock` — `dword_70D960` для мигания `levelup`.
    pub fn set_monitor(
        &mut self,
        index: usize,
        row: Option<&MonitorRow>,
        in_combat: bool,
        clock: f32,
    ) {
        let Some(monitor) = self.monitors.get_mut(index) else {
            return;
        };
        let Some(row) = row else {
            // `sub_4669B0` ведёт видимость по `*(record+4)`; без тела записи нет.
            for widget in &mut monitor.widgets {
                set_visible(widget, false);
            }
            return;
        };
        for widget in &mut monitor.widgets {
            set_visible(widget, true);
        }
        // Здоровье — БЕЗУСЛОВНО число: ветки `health`/`maxhealth` в `sub_4682A0` про режим боя не спрашивают.
        let health = [("health", row.health), ("maxhealth", row.max_health)];
        // ...а очки действия вне боя маскируются обе ([`MP_MASKED`]).
        let movement = [
            ("movepoints", row.movepoints),
            ("maxmovepoints", row.max_movepoints),
        ];
        for (name, value) in health {
            if let Some(widget) = monitor.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    // `itoa(value, buf, 10)`: основание десять, без выравнивания, знак минус.
                    style.text = value.to_string();
                }
            }
        }
        for (name, value) in movement {
            if let Some(widget) = monitor.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    style.text = if in_combat {
                        value.to_string()
                    } else {
                        MP_MASKED.to_owned()
                    };
                }
            }
        }
        // Бит 1 маски записи в `sub_4682A0`: оригинал ставит готовую картинку через слот 19 виджета; у `icon` в `PersonMonitor.txt` `static_states = 0` — одна картинка без цикла состояний.
        if let Some(widget) = monitor.widget_mut("icon") {
            let path = portrait_path(&row.sys_name, row.portrait);
            if let Body::Static(art) = &mut widget.body {
                // Нет портрета очищает КАРТИНКУ, а не прячет виджет: `sub_4682A0` видимость `icon` не трогает, а скрытие стоило монитору области клика (`icon` `16,11,50,45` — почти вся панель `0,0,108,56`, `Screen::hit_test` отвечает только за видимый виджет, монитор без портрета стал бы невыбираемым). Сравнить-и-записать: вызов раз в кадр ничего не аллоцирует, пока ничего не менялось ([`Self::sync`]).
                if art.images.first().map(String::as_str) != Some(path.as_str()) {
                    art.images = if path.is_empty() {
                        Vec::new()
                    } else {
                        vec![path]
                    };
                }
                art.state = 0;
            }
        }
        // Оверлеи, которыми порту нечем управлять, остаются погашенными. `invehicle` — исключение: сидящий в носителе боец зажигает его (`sub_4682A0`, бит 0 статуса). Биты 1/2/3 слова статуса — `inmovement`/`levelup`/`inpanic` ({ПСК sub_4682A0}: `visible(бит)`, у `levelup` ещё флаг панели `+84` и штамп `+88 = dword_70D960`; {ПСК sub_467800}: тик монитора переворачивает видимость, когда `dword_70D960 − штамп > 0.5`). `heartbeat` остаётся погашен — драйвера пульсирующей кнопки у порта нет.
        for name in ["heartbeat", "heartbeatmask"] {
            if let Some(widget) = monitor.widget_mut(name) {
                set_visible(widget, false);
            }
        }
        if let Some(widget) = monitor.widget_mut("inmovement") {
            set_visible(widget, row.in_movement);
        }
        if let Some(widget) = monitor.widget_mut("inpanic") {
            set_visible(widget, row.in_panic);
        }
        if let Some(widget) = monitor.widget_mut("levelup") {
            if row.levelup {
                if !self.levelup_lamp[index] {
                    // ≙ sub_4682A0: бит пришёл — зажечь и поставить штамп.
                    self.levelup_lamp[index] = true;
                    self.levelup_phase[index] = true;
                    self.levelup_stamp[index] = clock;
                } else if clock - self.levelup_stamp[index] > LEVELUP_BLINK_PERIOD {
                    // ≙ sub_467800: полпериода прошло — перевернуть фазу, переставить штамп.
                    self.levelup_phase[index] = !self.levelup_phase[index];
                    self.levelup_stamp[index] = clock;
                }
                set_visible(widget, self.levelup_phase[index]);
            } else {
                self.levelup_lamp[index] = false;
                set_visible(widget, false);
            }
        }
        if let Some(widget) = monitor.widget_mut("invehicle") {
            set_visible(widget, row.in_vehicle);
        }
    }

    /// Одна панель пула `vm0..vm5` против одной строки списка взлома; видна ТА, у которой есть строка ([`HudState::vehicles`]); «занято» = `live_vehicle_monitors` (как [`Self::monitors`]). Тексты — живые значения тела, MP вне боя маскируется веткой монитора ([`MP_MASKED`]). `icon` — `SetState(selected)`: состояние 1 зажигает `car_push.tga`, тот же признак «выделено сейчас», что кадр 22×15 значка (`IconExtended::SetState` `sub_466690`).
    pub fn set_vehicle_monitor(&mut self, index: usize, row: Option<&VehicleRow>, in_combat: bool) {
        let Some(panel) = self.vehicle_monitors.get_mut(index) else {
            return;
        };
        let Some(row) = row else {
            for widget in &mut panel.widgets {
                set_visible(widget, false);
            }
            return;
        };
        for widget in &mut panel.widgets {
            set_visible(widget, true);
        }
        for (name, value) in [("health", row.health), ("movepoints", row.movepoints)] {
            if let Some(widget) = panel.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    style.text = if name == "movepoints" && !in_combat {
                        MP_MASKED.to_owned()
                    } else {
                        value.to_string()
                    };
                }
            }
        }
        if let Some(widget) = panel.widget_mut("icon") {
            set_static_state(widget, usize::from(row.selected));
        }
    }

    /// Где верхний левый угол n-й панели `VehicleMonitor` в её листе: столбик вниз от правого верхнего угла с зазором `+2`, как `sub_463640` складывает стопку `pm0..pm5` (`i * (region.h + 2)`). Раскладка нескольких vm-панелей у оригинала не снята ({ВЫВ}: все шесть создаются на одном якоре `right_top`, чем рассованы — не найдено); выбран родственный узор той же эпохи ctor.
    fn vehicle_monitor_offset(&self, index: usize) -> (i32, i32) {
        let height = self
            .vehicle_monitors
            .first()
            .map_or(0, |panel| panel.sheet.height());
        (0, index as i32 * (height + MONITOR_GAP))
    }

    /// Весь HUD против одного кадра состояния игры: `sub_571B50` + `sub_571D00` + `sub_466B30` + `sub_4668F0` на пути «выбран», `sub_56BEC0` + `sub_567990` на пустом. Звать можно каждый кадр: каждая запись — сравнить-и-записать.
    pub fn sync(&mut self, state: &HudState) {
        self.ensure_monitor_capacity(state.monitor_capacity);
        self.live_monitors = state.monitors.len().min(self.monitors.len());
        for index in 0..self.monitors.len() {
            self.set_monitor(
                index,
                state.monitors.get(index),
                state.in_combat,
                state.clock_seconds,
            );
        }
        // Панели `vm0..vm5` — первыми строками списка взлома.
        self.live_vehicle_monitors = state.vehicles.len().min(VEHICLE_MONITORS);
        for index in 0..VEHICLE_MONITORS {
            self.set_vehicle_monitor(index, state.vehicles.get(index), state.in_combat);
        }
        // Панель поднята, пока в ней есть строки И она вообще выдвинута: убранная панель у оригинала за краем экрана (лист едет под край, `sub_467620`).
        self.message_visible = !state.messages.is_empty() && state.message_extent_px > 0;
        self.message_extent_px = state.message_extent_px;
        self.set_messages(&state.messages);

        // `sub_570080`/`sub_56B670` держат свои флаги и обновляются при любом выборе.
        self.set_toggle(5, state.roofs_hidden);
        self.set_toggle(9, state.visibility_shown);

        let Some(body) = state.selected.as_ref() else {
            // YOLO «группа отряда» ({ВЫВ решение порта}): при группе кнопки «бег» (0) и «сидя» (1) живут ниже, сброс их не трогает.
            let kept: &[usize] = if state.group.is_some() { &[0, 1] } else { &[] };
            // ≙ `sub_56BEC0`: все переключатели выключены, четыре кнопки действий отключены, тело очищено.
            // Кнопка крыш (5) здесь не гасится: у оригинала `sub_56BEC0` — однократный путь конструктора формы, и сразу за `sub_466610(5, 0)` он зовёт `sub_570080`, который переворачивает её в `1` и прячет крыши ({ДИЗ 0x56BEC0}); итог — «крыши сняты, кнопка горит», то есть ровно строка `set_toggle(5, roofs_hidden)` выше. Порт проходит этот путь каждый кадр без выделенного, и гашение пятой стёрло бы состояние, из которого `Home` читает крыши ([`ROOF_BUTTON`]).
            for button in [0, 1, 3, 8, 7] {
                if !kept.contains(&button) {
                    self.set_toggle(button, false);
                }
            }
            for button in [3, 2, 1, 0, 12, 11, 10, 13] {
                if !kept.contains(&button) {
                    self.set_button_enabled(button, false);
                }
            }
            // Порядок пути «выбран» (`sub_571D00`): включение, затем вид поверх.
            if let Some(group) = &state.group {
                self.set_button_enabled(1, group.can_crouch);
                self.set_button_enabled(0, group.can_run);
                self.set_toggle_look(1, group.crouching);
                self.set_toggle_look(0, group.running);
            }
            // ≙ `sub_567990`: три повторяемых выключены, оружия и цен нет.
            for repeat in 0..REPEATS.len() {
                self.set_repeat_enabled(repeat, false);
            }
            self.set_weapon(None, "");
            self.set_shot_costs([
                (String::new(), COST_AFFORDABLE),
                (String::new(), COST_AFFORDABLE),
                (String::new(), COST_AFFORDABLE),
            ]);
            self.set_body_state([0; 5]);
            return;
        };

        // ≙ `sub_571B50`.
        self.set_body_state(body_state(body.wounds, body.effects));
        // ≙ `sub_571D00` в его порядке (существен и неочевиден): четыре enable идут ДО четырёх toggle, а toggle пишет состояние `0` или `1` поверх enable, поэтому на пути «выбран» серая `_gray` картинка `run`/`sit`, которые телу недоступны, сразу затирается и не видна. Порядок оригинала (`0x571D00`: `sub_464830` ×4, затем `sub_466610` ×4); `sub_56BEC0` доказывает, что это не ошибка чтения: путь «снят выбор» идёт в обратном порядке (toggle, затем enable), и там остаётся серая.
        self.set_button_enabled(3, true);
        self.set_button_enabled(2, true);
        self.set_button_enabled(1, body.can_crouch);
        self.set_button_enabled(0, body.can_run);
        self.set_toggle(1, body.crouching);
        self.set_toggle(0, body.running);
        self.set_toggle(3, body.sticky_use);
        self.set_toggle(2, body.sticky_hack);
        self.set_button_enabled(13, true);
        self.set_toggle(13, body.fast_access);
        // Три кнопки режима огня включены, пока есть оружие, ЕЁ имеющее. Enable и toggle — по одной кнопке и в этом порядке (toggle затирает картинку enable, см. порядок `sub_571D00`): режим, которым оружие не стреляет, остаётся на серой `_p` картинке из enable, как у `sub_567990` для безоружного. Условие — «активный предмет — ОРУЖИЕ» (ветка `sub_56F860`), а не «иконка что-то показывает» (граната тоже).
        for (index, button) in [12, 11, 10].into_iter().enumerate() {
            let available = body.active_is_weapon && body.shot_costs[index].is_some();
            self.set_button_enabled(button, available);
            if available {
                self.set_toggle(button, body.fire_mode == index);
            }
        }
        self.set_repeat_enabled(0, body.can_reload);
        // Две стрелки следуют условию `sub_572D00`: `+72` хранилища читается как `== 1`, а не «тело вооружено» (чем порт считал раньше, recon не подтверждает). `sub_56DE20` отвергает обе ветки под тем же условием — включённая мёртвая стрелка была единственным, что давало старое чтение.
        self.set_repeat_enabled(1, body.fast_access);
        self.set_repeat_enabled(2, body.fast_access);
        self.set_weapon(body.weapon_icon.as_deref(), &body.ammo_text);
        self.set_shot_costs(shot_cost_texts(
            body.shot_costs,
            body.current_mp,
            state.in_combat,
        ));
    }

    /// `message_box` окна сообщений, новые строки последними ≙ то, что `sub_56E350` накапливает в `textbox` оригинала; пишется в НЕсдвинутый оверлей [`Self::message_text`], прижимающий строки к низу коробки.
    fn set_messages(&mut self, lines: &[String]) {
        if let Some(widget) = self.message_text.widget_mut("message_box") {
            if let Body::TextBox(text_box) = &mut widget.body {
                text_box.style.text = lines.join("\n");
            }
        }
        // `message_control` — колонка протяжённости рядом с панелью; принадлежит `GameScreen`, а не окну, зажигает её только `sub_4657B0`.
        if lines.is_empty() {
            self.set_state("message_control", 0);
        }
    }

    /// ≙ `GameScreen::onStaticEvent`, слот 42 (`sub_4657B0`, `0x4657B0`): что значит клик по именованному виджету. Три блока оригинала в его порядке: четырнадцать пар по ИНДЕКСУ, три повторяемых (перерисовывают себя), три ветки по имени; прочее — `None` (функция падает с конца).
    /// ≙ `sub_4BB100`: `child.visible && child.enabled` — может ли виджет взять мышь и поднять событие вообще?
    #[must_use]
    pub fn accepts_input(&self, name: &str) -> bool {
        self.screen
            .widget(name)
            .is_some_and(|widget| widget.visible && widget.enabled)
    }

    /// [`Self::on_static_event`] за этим условием — то, что нужно держателю [`HudHit::Widget`].
    pub fn act(&mut self, name: &str, event: WidgetEvent) -> Option<HudAction> {
        if !self.accepts_input(name) {
            return None;
        }
        self.on_static_event(name, event)
    }

    pub fn on_static_event(&mut self, name: &str, event: WidgetEvent) -> Option<HudAction> {
        if let Some(button) = BUTTONS
            .iter()
            .position(|&(_, hot)| hot == name)
            .or_else(|| BUTTONS.iter().position(|&(base, _)| base == name))
        {
            if event == WidgetEvent::Press {
                return button_action(button);
            }
            return None;
        }
        if let Some(repeat) = REPEATS.iter().position(|&repeat| repeat == name) {
            match event {
                WidgetEvent::Press => self.set_state(name, 1),
                WidgetEvent::Click => {
                    self.set_state(name, 0);
                    return repeat_action(repeat);
                }
                WidgetEvent::Enter => self.set_state(name, 1),
                WidgetEvent::Leave => self.set_state(name, 0),
                WidgetEvent::AltPress => {}
            }
            return None;
        }
        match (name, event) {
            // ПРАВАЯ колонка (`GameScreen.txt`): протяжённость. `sub_4657B0` встраивает `sub_464BA0` (верхняя зона: полушаг к выдвинутому) / `sub_4647A0` (нижняя: полушаг к убранному) и зажигает картинку колонки.
            ("message_up", WidgetEvent::Press) => {
                self.set_state("message_control", 2);
                Some(HudAction::ExpandMessages)
            }
            ("message_down", WidgetEvent::Press) => {
                self.set_state("message_control", 1);
                Some(HudAction::CollapseMessages)
            }
            ("message_up" | "message_down", WidgetEvent::Click | WidgetEvent::Leave) => {
                self.set_state("message_control", 0);
                None
            }
            // СОБСТВЕННАЯ левая колонка панели (`MessageWindow.txt`): прокрутка текста на строку, `sub_465BD0` — слот текстбокса `+220` с шагом `1`, колонка `message_scroll` зажигается `sub_4BC060(2)`/`(1)`.
            ("message_scroll_up", WidgetEvent::Press | WidgetEvent::Enter) => {
                self.set_message_state("message_scroll", 2);
                Some(HudAction::ScrollMessagesUp)
            }
            ("message_scroll_down", WidgetEvent::Press | WidgetEvent::Enter) => {
                self.set_message_state("message_scroll", 1);
                Some(HudAction::ScrollMessagesDown)
            }
            (
                "message_scroll_up" | "message_scroll_down",
                WidgetEvent::Click | WidgetEvent::Leave,
            ) => {
                self.set_message_state("message_scroll", 0);
                None
            }
            // {ДИЗ} `sub_56E1A0`: нажатие ЛКМ (`dword_70DA54`) → `sub_56B5D0`, нажатие ПКМ (`dword_70DA60`) → `sub_550410` (описание). Окно описания на ЛКМ — дефект порта (сканер открывал «инфо»).
            ("weapon_icon", WidgetEvent::Press) => Some(HudAction::UseActiveItem),
            ("weapon_icon", WidgetEvent::AltPress) => Some(HudAction::DescribeWeapon),
            _ => None,
        }
    }

    /// Попадает ли точка устройства в интерфейс вообще и во что. Этот ответ `GameScene::handle_tactical_click` передавал литералом `false`: клик, который съел HUD, не должен ещё и двигать тело. Порядок — z-порядок оригинала: панели — дети, созданные ПОСЛЕ строк таблицы, лежат сверху и проверяются первыми.
    #[must_use]
    pub fn hit_test(&self, x: i32, y: i32) -> Option<HudHit> {
        let (width, height) = self.size;
        // Строки `GameScreen` спрашиваются ПЕРВЫМИ. Лист панели шириной `230..630`, а правая колонка `message_control` начинается с `x=614`, колонка ПЕРЕКРЫВАЕТ правый край панели — и у оригинала побеждает колонка: панель — вложенный `Dialog`, нарисованный под строками родителя, фокус мыши ходит в том же порядке ([`Self::draw`]). По той же причине на краю `metal2` и `journal`.
        // `Widget::HitTest` (слот 8, `sub_4BAA50`) проверяет только ВИДИМОСТЬ — `enabled` дело `sub_4BB100` этажом выше, где решается, кто берёт ФОКУС. Вопросы разные: этот обязан ответить «да» для непрозрачной рамки `metal` (строка `widget`, рождена отключённой — клик по панели не должен двигать тело позади), а [`Self::act`] тот же виджет отвергает.
        if let Some(widget) = self.screen.hit_test(x, y) {
            return Some(HudHit::Widget(widget.name.clone()));
        }
        if self.message_visible {
            let (mx, my) = Hud::panel_offset(Hud::panel_link(&self.message_window), width, height);
            // Лист рисуется СДВИНУТЫМ (текущая высота ящика, [`Self::draw`]) — стрелки едут с ним, hit-test спрашивает в сдвинутом месте. Сам лист отвечает и там, где видимого виджета нет (его `message_box` не рисуется): панель съедает клик в любом случае.
            let shift = MESSAGE_SHEET_HEIGHT - self.message_extent_px;
            let (local_x, local_y) = (x - mx, y - my - shift);
            if self.message_window.sheet.contains(local_x, local_y) {
                if let Some(widget) = self
                    .message_window
                    .hit_test(local_x, local_y)
                    .filter(|widget| widget.enabled)
                {
                    if matches!(
                        widget.name.as_str(),
                        "message_scroll_up" | "message_scroll_down"
                    ) {
                        return Some(HudHit::Widget(widget.name.clone()));
                    }
                }
                return Some(HudHit::MessageWindow);
            }
        }
        for index in 0..self.shown_monitors() {
            let Some(monitor) = self.monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(monitor), width, height);
            let (sx, sy) = self.monitor_offset(index);
            if monitor.hit_test(x - px - sx, y - py - sy).is_some() {
                return Some(HudHit::Monitor(index));
            }
        }
        // Строки `VehicleMonitor` — поверх всего (панели пула — дети, созданные ПОСЛЕ мониторов: тот же z-порядок, что у левой стопки).
        for index in 0..self.live_vehicle_monitors {
            let Some(panel) = self.vehicle_monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(panel), width, height);
            let (sx, sy) = self.vehicle_monitor_offset(index);
            if panel.hit_test(x - px - sx, y - py - sy).is_some() {
                return Some(HudHit::VehicleMonitor(index));
            }
        }
        None
    }

    /// Всё, что HUD рисует в этом кадре, в порядке оригинала. Лист панели идёт ПЕРВЫМ — под строками `GameScreen`: шипнутые листы пересекаются намеренно (панель `230..630`, `metal2` с `592`, колонка `message_control` с `614`), и оригинал показывает колонку и металл поверх края панели (живой прогон: оба видны); прежде порт рисовал панель последней и закрывал кнопки.
    ///
    /// Панель приклеена к НИЗУ экрана и растёт ВВЕРХ: лист рисуется сдвинутым ВНИЗ на `height − extent`, его верхний край (заголовок терминала) едет на `215 + shift`, а всё ниже видимой полосы — верхняя часть самого листа, никогда не дыра над нижним краем. Текстбокс НЕ скользит: оригинал пере-регионирует его каждый кадр (`sub_467620`) — здесь НЕсдвинутый оверлей [`Self::message_text`] под той же обрезкой, строки у низа коробки. Протяжённость анимируется `144.96 px/s` в сцене (`this+100` `sub_467620`); draw — один кадр этого полёта.
    pub fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        let (width, height) = self.size;
        if self.message_visible {
            let (mx, my) = Hud::panel_offset(Hud::panel_link(&self.message_window), width, height);
            let (_, sheet_top, _, sheet_bottom) = self.message_window.sheet.bounds();
            // Текущий сдвиг ящика: выдвинут полностью — лист дома, меньше — едет вниз, видимая полоса кончается у низа экрана.
            let shift = MESSAGE_SHEET_HEIGHT - self.message_extent_px;
            let strip = [
                clip[0],
                (sheet_top + my + shift).max(clip[1]),
                clip[2],
                (sheet_bottom + my).min(clip[3]),
            ];
            builder.screen_at(&self.message_window, mx, my + shift, strip);
            builder.screen_at(&self.message_text, mx, my, strip);
        }
        builder.screen(&self.screen, clip);
        // `weapon_icon` — `static` вообще БЕЗ картинок состояний (`static_states` пуст): `sub_466B30` даёт картинку через `SetImage`, слот 19, и центрует. Обход по таблице это не покрывает, поэтому рисуется здесь — безопасно последним: четыре следующие строки (`ammo_desc` и три цены) лежат выше и ниже её коробки.
        if let Some(icon) = self.screen.widget("weapon_icon") {
            if let (true, Some(picture)) = (icon.visible, icon.image.as_deref()) {
                let (left, top, right, bottom) = icon.region.bounds();
                builder.picture_centered(picture, [left, top, right, bottom], clip);
            }
        }
        for index in 0..self.shown_monitors() {
            let Some(monitor) = self.monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(monitor), width, height);
            let (sx, sy) = self.monitor_offset(index);
            builder.screen_at(monitor, px + sx, py + sy, clip);
        }
        // Панели `vm0..vm5` — последними, поверх строк `GameScreen` (вложенные диалоги рисуются после листа-хозяина).
        for index in 0..self.live_vehicle_monitors {
            let Some(panel) = self.vehicle_monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(panel), width, height);
            let (sx, sy) = self.vehicle_monitor_offset(index);
            builder.screen_at(panel, px + sx, py + sy, clip);
        }
    }

    /// Все картинки и гарнитуры HUD и панелей — для загрузчика.
    #[must_use]
    pub fn assets(&self) -> super::ui::ScreenAssets {
        let mut assets = super::ui::screen_assets(&self.screen);
        let panels = std::iter::once(&self.message_window)
            .chain(self.monitors.first())
            .chain(self.vehicle_monitors.first());
        for screen in panels {
            let more = super::ui::screen_assets(screen);
            assets.pictures.extend(more.pictures);
            assets.fonts.extend(more.fonts);
        }
        assets
    }
}
