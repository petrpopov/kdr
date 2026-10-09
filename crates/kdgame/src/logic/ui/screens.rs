//! Машина состояний внутриигровых экранов, применение якорей и два сеттера виджетов — всё, что
//! ДВИЖЕТ [`Screen`] после того, как его построил [`crate::logic::interface`]
//! (он намеренно инертен: разбирает и ищет попадание, регионы не меняет). Здесь другая половина: ей
//! нужно то, чего загрузчик не знает, — ТЕКУЩИЙ видеорежим и живое состояние игры.
//!
//! # Три функции оригинала
//! * `Screens::show` (`sub_4816D0`, `0x4816D0`) — одиннадцать состояний, каждое называет дочерний
//!   `Scripts/interface/<Name>.txt` у `GameScreen`: [`GameScreenState`].
//! * `Dialog::ApplyAnchors` (слот 40, `sub_45CC10`, `0x45CC10`) — ЕДИНСТВЕННАЯ адаптация движка к
//!   экрану больше авторского: [`apply_anchors`].
//! * `Static::SetState` (`sub_4BC060`, `0x4BC060`) — какая картинка `static` показана:
//!   [`set_static_state`].
//!
//! # Виртуального холста нет: виджеты живут в абсолютных пикселях устройства
//!
//! Линейный проход по всем 10041 декомпилированным функциям: делений на `800.0`, `600.0`, `640.0`,
//! `480.0` — **ноль**; `1024.0`/`768.0` принадлежат `Lagoon`, корневому классу вне дерева `Widget`.
//! Авторская база — **640x480**, зашита в `Dialog::Dialog` (`0x45C9AD`: `mov [esi+0x4C], 0x280` /
//! `mov [esi+0x50], 0x1E0`) ПОСЛЕ чтения таблицы, поэтому одинакова у всех 43 экранов, включая семь
//! с листом `0,0,800,600`. Всё, что получает больший экран, — [`apply_anchors`]: пять угловых
//! правил и растяжка региона экрана на `(0, 0, W, H)`.

use crate::logic::interface::{Body, Link, Region, Screen, Widget};

/// ≙ `sub_4816D0` (`0x4816D0`): какой дочерний экран `GameScreen` показан.
/// Коды — метки `switch`, имена — строки, с которыми он сравнивает (каждая — реальный
/// `Scripts/interface/<Name>.txt`). У двух состояний есть побочный эффект оригинала, которого порт
/// ещё не воспроизводит; отмечено на вариантах.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameScreenState {
    /// Убрать всё (`sub_47B860(1)`, `sub_468050(gameScreen)`) — чистый HUD.
    #[default]
    None = 0,
    Inventory = 1,
    Trade = 2,
    Journal = 3,
    Dialog = 4,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    HeroInfo = 5,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    Helper = 6,
    /// Also `sub_465160(gameScreen)`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    Options = 7,
    /// Ещё `sub_47B860(0)` — гасит рисование курсора игры (`GameScene::game_mouse_cursor_drawn`). Входит `HMForm::on_enter` (`sub_5502B0`) в начале хода компьютерной стороны.
    HiddenMovement = 8,
    /// Also `sub_47B860(0)`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    Panic = 9,
    Description = 10,
}

impl GameScreenState {
    /// Все состояния в порядке кодов — таблица, по которой переключается `sub_4816D0`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const ALL: [GameScreenState; 11] = [
        GameScreenState::None,
        GameScreenState::Inventory,
        GameScreenState::Trade,
        GameScreenState::Journal,
        GameScreenState::Dialog,
        GameScreenState::HeroInfo,
        GameScreenState::Helper,
        GameScreenState::Options,
        GameScreenState::HiddenMovement,
        GameScreenState::Panic,
        GameScreenState::Description,
    ];

    /// Аргумент `sub_4816D0`.
    /// Код вне `0..=10` попадает в `default:` и ничего не меняет — для вызывающего с чужим числом
    /// это `None`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn from_code(code: i32) -> Option<GameScreenState> {
        GameScreenState::ALL
            .into_iter()
            .find(|state| *state as i32 == code)
    }

    /// Основа имени `Scripts/interface/<Name>.txt`, которую активирует состояние, или `None` для
    /// [`GameScreenState::None`] (ничего не активирует).
    #[must_use]
    pub fn screen_name(self) -> Option<&'static str> {
        Some(match self {
            GameScreenState::None => return None,
            GameScreenState::Inventory => "InventoryScreen",
            GameScreenState::Trade => "TradeScreen",
            GameScreenState::Journal => "JournalScreen",
            GameScreenState::Dialog => "DialogScreen",
            GameScreenState::HeroInfo => "HeroInfoScreen",
            GameScreenState::Helper => "HelperScreen",
            GameScreenState::Options => "OptionsScreen",
            GameScreenState::HiddenMovement => "HiddenMovementScreen",
            GameScreenState::Panic => "PanicScreen",
            GameScreenState::Description => "DescriptionScreen",
        })
    }
}

/// ≙ три глобальных флага, которые открыватели экранов переключают ВОКРУГ вызова `sub_4816D0` — вся
/// «модальность» оригинала. Читатели найдены линейным сканом образа по литералу адреса (псевдокод
/// не видит чтение, на котором декомпилятор споткнулся):
///
/// | поле | глобал | писатель | кто читает |
/// |---|---|---|---|
/// | [`Gates::world_render`] | `byte_70BC94` | `sub_522560` → `sub_4037F0` | геттер `sub_4037C0` зовут 17 функций: 3-D кадр `sub_4034F0`, мувер, поворот, действия тела, трассеры, звук эффектов (список — у `FormMgr::curtain_sound`) |
/// | [`Gates::camera_input`] | `byte_6F1001` | `sub_522510` | `sub_402CF0`, тик ввода камеры — **ровно 2 ссылки в образе**: запись и это чтение |
/// | [`Gates::sound_groups`] | — | `sub_522520` | `Muffle::ISound::instance()->vt[13](id, !on)` для id `3`, `5`, `2` |
///
/// **`sub_522510` — НЕ пауза мира**: единственный читатель — тик ввода камеры, открытый экран
/// отнимает КАМЕРУ, а мир идёт и рисуется. Не рисует мир и ускоряет действия тел [`Gates::world_render`]; сбрасывает его `HMForm::activate` (`sub_5502B0`) и `HMForm::tick` (`sub_54F490`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gates {
    /// `byte_70BC94`: рисует ли `sub_4034F0` 3-D мир вообще.
    pub world_render: bool,
    /// `byte_6F1001`: читает ли `sub_402CF0` клавиши камеры, колесо и край экрана.
    pub camera_input: bool,
    /// Слышны ли три звуковых id из [`CURTAIN_SOUND_GROUPS`].
    pub sound_groups: bool,
}

impl Default for Gates {
    /// Обычная игра: всё включено — так возвращает `sub_550490` (назад в игру).
    fn default() -> Gates {
        Gates {
            world_render: true,
            camera_input: true,
            sound_groups: true,
        }
    }
}

/// Три звуковых id, которые `sub_522520` передаёт в слот 13 `Muffle::ISound`, в порядке оригинала.
/// **Доказано:** форма вызова — слот 13 (`vt+52`), `(id, on == 0)` (второй — «заглушить»; обычная
/// игра `sub_522520(1)`, занавес `sub_522520(0)`), id буквально `3`, `5`, `2`. ⚠️ **Предположено,
/// НЕ доказано:** что id называют. В `muffle.dll` слот 13 (`0x10016F10`) индексирует массив групп
/// по id (`mov ecx,[esi+eax*4+0x10]` @ `0x1001AEE2`) и зовёт слот 3 найденного; групп **7** (корень
/// + шесть из цикла `mov ebx, 6` @ `0x10019CB9`), слоты в `muffle` не названы. Лексер `.seng` знает
///   шесть категорий в порядке `theme`(13) `effect`(14) `speech`(15) `menu`(16) `ambient`(17)
///   `debug`(18). `muffle::group_index` предполагает корень = 0 и категории = 1..6, и тогда id —
///   **`speech`, `ambient`, `effect`**: набор, который занавес разумно глушит, оставляя музыку и
///   щелчки интерфейса. Закрыть риск может только живой захват.
pub const CURTAIN_SOUND_GROUPS: [u8; 3] = [3, 5, 2];

/// ≙ синглтон `Session` (`dword_70FDE0`, `sub_54F5D0`) в части экранов: какой внутриигровой экран
/// поднят и каковы три [`Gates`]. **ОДИН текущий экран, стека нет — установлено.** Сессия держит
/// кэш из шести форм (`session+2` `HMForm`, `+3` `ShopFormImp`, `+4` `GameFormImp`, `+5`
/// `PanicForm`, `+6` `InventoryFormImp3`, `+8` `JournalForm`) и **один** указатель текущей формы в
/// `session+0`. Каждый открыватель: построить-или-взять форму, положить в `session+0`, вызвать слот
/// 1, переключить флаги, разослать событие `0xE`. Слот 1 доходит до `sub_4816D0` — единственного
/// места смены экрана (`GameFormImp` → `sub_56F9F0` → `(0)`, `InventoryFormImp3` → `sub_58AB00` →
/// `(1)`, `ShopFormImp` → `sub_588C30` → `(2)`, `JournalForm` → `sub_591A70` → `(3)`, `HMForm` →
/// `sub_5502B0` → `(8)`, `PanicForm` → `sub_56FB10` → `(9)`), он активирует один дочерний экран
/// `GameScreen` и помнит его в `gameScreen+160`. Модальность — ОТКЛЮЧЕНИЕМ СОСЕДЕЙ (`sub_466FC0`
/// обходит всех детей и сбрасывает байт ввода, щадя только `"HeroInfoScreen"`), а не стеком.
/// Событие `0xE` экран не меняет: `sub_50F660` — рассылка подписчикам, нагрузка (`1` игра, `2`
/// торговля, `3` скрытое движение, `4` журнал, `5` инвентарь) — состояние внешнего приложения.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Screens {
    current: GameScreenState,
    gates: Gates,
}

impl Screens {
    #[must_use]
    pub fn new() -> Screens {
        Screens::default()
    }

    /// ≙ `Screens::show` (`sub_4816D0`, `0x4816D0`) ОДИН — смена экрана без смены флагов.
    /// Три открывателя оригинала зовут его голым: `sub_54FBC0` (меню игры, код 7), `sub_54F7A0` и
    /// `sub_54F8F0` (описание предмета, код 10); ни один флаги не трогает, поэтому камера отвечает
    /// на стрелки и под открытым `OptionsScreen`. Это поведение оригинала, а не пропуск
    /// ([`Screens::open`]).
    pub fn show(&mut self, state: GameScreenState) {
        self.current = state;
    }

    /// ≙ открыватель сессии для `state`: `sub_4816D0` плюс флаги, которые переключает именно этот
    /// открыватель. Колонка флагов зависит от ОТКРЫВАТЕЛЯ и несимметрична, поэтому выписана:
    ///
    /// | открыватель | состояние | `world_render` | `camera_input` | `sound_groups` |
    /// |---|---|---|---|---|
    /// | `sub_550490` назад в игру | [`GameScreenState::None`] | `1` | `1` | `1` |
    /// | `sub_550850` | `Inventory` | — | `0` | — |
    /// | `sub_550E90` | `Trade` | — | `0` | — |
    /// | `sub_550960` | `Journal` | — | `0` | — |
    /// | `sub_550550` + `sub_5502B0` | `HiddenMovement` | **`0`** | `0` | **`0`** |
    /// | `sub_550B40` | `Panic` | `1` | `0` | `1` |
    /// | `sub_54FBC0` / `sub_54F7A0` / `sub_54F8F0` | `Options`, `Description` | — | — | — |
    ///
    /// Прочерк — «открыватель этот глобал не пишет», флаг сохраняет прежнее; восстанавливает лишь
    /// открыватель «назад в игру», и «подчищать» пропуски в симметричную пару включить/выключить
    /// нельзя.
    pub fn open(&mut self, state: GameScreenState) {
        match state {
            GameScreenState::None => {
                self.set_world_render(true);
                self.set_camera_input(true);
                self.set_sound_groups(true);
            }
            GameScreenState::Inventory | GameScreenState::Trade | GameScreenState::Journal => {
                self.set_camera_input(false);
            }
            GameScreenState::HiddenMovement => {
                self.set_camera_input(false);
                self.set_world_render(false);
                self.set_sound_groups(false);
            }
            GameScreenState::Panic => {
                self.set_world_render(true);
                self.set_sound_groups(true);
                self.set_camera_input(false);
            }
            // `sub_54FBC0` / `sub_54F7A0` / `sub_54F8F0` флагов не пишут вовсе. `Dialog` (код 4) и
            // `Helper` (код 6) здесь потому, что их открыватели НЕ найдены (`sub_4816D0` —
            // единственный найденный вызывающий), а не потому что прочитаны пустыми; не трогать
            // флаги — осторожное чтение, как у двух голых (`Options`, `Description`).
            GameScreenState::HeroInfo
            | GameScreenState::Helper
            | GameScreenState::Options
            | GameScreenState::Dialog
            | GameScreenState::Description => {}
        }
        self.show(state);
    }

    #[must_use]
    pub fn current(self) -> GameScreenState {
        self.current
    }

    /// Три глобала как они стоят сейчас.
    #[must_use]
    pub fn gates(self) -> Gates {
        self.gates
    }

    /// ≙ `sub_522560(on)` → `sub_4037F0` → `byte_70BC94 = on`.
    /// Публично: занавес скрытого движения пишет его и на СВОИХ часах, не только при смене экрана:
    /// `sub_54F490` переключает все три каждый период `HMForm::tick`
    /// ([`crate::logic::hidden_movement_screen::FormMgr`]); оба писателя должны попадать в один
    /// флаг, как в один глобал оригинала.
    pub fn set_world_render(&mut self, on: bool) {
        self.gates.world_render = on;
    }

    /// ≙ `sub_522510(on)` → `byte_6F1001 = on`: читает ли `sub_402CF0` камеру вообще.
    pub fn set_camera_input(&mut self, on: bool) {
        self.gates.camera_input = on;
    }

    /// ≙ `sub_522520(on)`: `ISound::vt[13](id, on == 0)` по [`CURTAIN_SOUND_GROUPS`].
    /// Запись доходит до микшера отсюда и только при смене, как у оригинала: `sub_522520` — сам
    /// сеттер, три вызова vtable — всё его тело. Раньше три id подтверждались раз в кадр с тика
    /// камеры — 180 межпоточных сообщений в секунду «ничего не изменилось».
    pub fn set_sound_groups(&mut self, on: bool) {
        if self.gates.sound_groups == on {
            return;
        }
        self.gates.sound_groups = on;
        apply_sound_groups(on);
    }

    /// Основа `.txt` того, что поднято, или `None`, когда поднят только HUD.
    #[must_use]
    pub fn current_name(self) -> Option<&'static str> {
        self.current.screen_name()
    }
}

/// ≙ `Dialog::ApplyAnchors`, слот 40 (`sub_45CC10`, `0x45CC10`): переставить якорные виджеты под
/// экран `width` x `height` пикселей устройства. Три подробности (`0x45CC10..0x45CD2E`), все важны:
/// 1. **ИНКРЕМЕНТАЛЬНО.** Дельта против
///    [`Screen::applied_size`](crate::logic::interface::Screen::applied_size) — размера прошлого
///    применения (засеян 640x480 конструктором `Dialog`), а не против базы. Повтор при том же
///    размере возвращается сразу (`test esi,esi; jne / test edi,edi; je` на `0x45CC48`): вызов
///    каждый кадр бесплатен и не уплывает.
/// 2. **`left_top` — ПУСТАЯ ВЕТКА.** `switch` — `add eax,-2; cmp eax,3; ja default`: коды 0 и 1
///    проваливаются, виджет остаётся на авторских координатах (поведение оригинала, не дыра порта).
/// 3. **`center` делит со ЗНАКОМ с усечением к нулю** (`cdq; sub eax,edx; sar eax,1`) — это `/ 2`
///    Rust, а НЕ `>> 1`: у виджета шире экрана они расходятся на единицу. `SetPos` (слот 23) —
///    ОТНОСИТЕЛЬНЫЙ сдвиг, `MoveTo` (слот 24) — АБСОЛЮТНАЯ постановка (нужна только `center`).
///    Регион самого экрана сначала растягивается на `(0, 0, width, height)` (`sub_4BA8C0(loc, 0, 0,
///    ScreenW, ScreenH)`), и всё окно — область попадания при любом разрешении.
pub fn apply_anchors(screen: &mut Screen, width: i32, height: i32) {
    let dx = width - screen.applied_size.0;
    let dy = height - screen.applied_size.1;
    screen.applied_size = (width, height);
    if dx == 0 && dy == 0 {
        return;
    }
    screen.sheet = Region::rect(0, 0, width, height);
    // Клон, потому что карту обходят, мутируя виджеты; оригинал обходит `std::map` сырых `Widget*`
    // и этой проблемы не имеет.
    for (name, link) in screen.anchors.clone() {
        let Some(widget) = screen.widget_mut(&name) else {
            continue;
        };
        match link {
            // Коды 0 и 1 — `default` у `switch`.
            Link::None | Link::LeftTop => {}
            Link::LeftBottom => widget.region.translate(0, dy),
            Link::RightTop => widget.region.translate(dx, 0),
            Link::RightBottom => widget.region.translate(dx, dy),
            Link::Center => {
                let (left, top, right, bottom) = widget.region.bounds();
                // `MoveTo(x, y)` == `SetPos(x - left, y - top)` (слот 24, `sub_4BAC20`).
                let x = (width - (right - left)) / 2;
                let y = (height - (bottom - top)) / 2;
                widget.region.translate(x - left, y - top);
            }
        }
    }
}

/// ≙ `sub_45CC10` `case 5` в применении `GameScreen` ко ВЛОЖЕННОМУ экрану: всё окно в середину
/// устройства, внутри ничего не двигать.
///
/// # Почему вложенный экран не якорится как лист виджетов
///
/// {ДИЗ} `sub_461C70` (конструктор `GameScreen`) регистрирует каждый внутриигровой экран ОДНИМ
/// вызовом `sub_45CDC0(this, child, 5)`, где `5` — [`Link::Center`]: `InventoryScreen`,
/// `TradeScreen`, `JournalScreen`, `DialogScreen`, `HeroInfoScreen`, `HelperScreen`,
/// `FlagDescScreen`, `HiddenMovementScreen`, `PanicScreen`. Три панели HUD в том же списке — с
/// другими кодами (`WeaponIcon` `2`, `MessageWindow` `4`, шесть `VehicleMonitor` `3`;
/// [`crate::level::hud::Hud`]). Слот 40 ([`apply_anchors`]) зовётся только на листе-ХОЗЯИНЕ: четыре
/// прямых вызывающих — `sub_461C70` и конструкторы трёх шелл-меню `sub_475660` / `sub_4757D0` /
/// `sub_4758F0`, каждый регистрирует содержимое с кодом `5` и якорит СЕБЯ. Вложенный экран дочерние
/// виджеты не пере-якорит: ставится целиком, содержимое сохраняет места листа, потому что `SetPos`
/// (слот 23, `sub_4BABC0`) пишет МАТРИЦУ ПЕРЕНОСА в `Widget::Location`, а не двигает
/// прямоугольники. У порта регион виджета хранится ОТНОСИТЕЛЬНО
/// [`Screen::origin`](crate::logic::interface::Screen::origin) (`Screen::from_table` вычитает при
/// загрузке), так что сдвиг листа И ЕСТЬ матрица переноса. Возвращает новый левый верх окна —
/// смещение для слоёв в собственных координатах экрана (сетки слотов
/// `InventoryScreen`/`TradeScreen` и три вложенных листа `JournalScreen` идут из своих таблиц). ⛔
/// Прогон [`apply_anchors`] по этим экранам на листе, чей фон меньше окна (`DialogScreen`,
/// `0,0,500,300`), уводил рамку в угол, текст — в середину ЭКРАНА, а `back` — в правый низ (живой
/// прогон).
pub fn center_child_screen(screen: &mut Screen, width: i32, height: i32) -> (i32, i32) {
    let (left, top, right, bottom) = screen.sheet.bounds();
    // То же деление со знаком и усечением к нулю, что [`apply_anchors`] доказывает для
    // `Link::Center` (`cdq; sub eax,edx; sar eax,1`), и тот же абсолютный `MoveTo` (слот 24,
    // `sub_4BAC20`).
    let x = (width - (right - left)) / 2;
    let y = (height - (bottom - top)) / 2;
    screen.sheet.translate(x - left, y - top);
    (x, y)
}

/// ≙ `Static::SetState` (`sub_4BC060`, `0x4BC060`): выбрать, какая картинка `static` показана.
/// Оригинал сверяет индекс с ЧИСЛОМ картинок (`this[19] = i; this[6] = images[i]` только при `i <
/// count`) и иначе виджет не трогает — воспроизведено. Не-`static` виджет тоже не трогается: на
/// этом строится `sub_4657B0`, обходящий смешанный список виджетов HUD.
/// Возвращает, изменилось ли что-то — чтобы флаг перерисовки не врал.
pub fn set_static_state(widget: &mut Widget, state: usize) -> bool {
    let Body::Static(art) = &mut widget.body else {
        return false;
    };
    if state >= art.images.len() {
        return false;
    }
    let changed = art.state != state;
    art.state = state;
    changed
}

/// ≙ тело `sub_522520(on)`: три id из [`CURTAIN_SOUND_GROUPS`], каждый в слот 13 `ISound` с `on ==
/// 0` как «заглушить».
/// Без поднятого звука ничего не делает (`Sound::with` отвечает `None`) — в этом состоянии идут все
/// тесты.
pub fn apply_sound_groups(on: bool) {
    let _ = crate::sound_with(|sound| {
        for group in CURTAIN_SOUND_GROUPS {
            sound.set_group_muted(usize::from(group), !on);
        }
    });
}

/// ≙ `Widget::SetVisible`, слот 17 (`sub_4BB5B0`, `0x4BB5B0`): байт `+20`.
/// ОТСТУПЛЕНИЕ: при скрытии оригинал ещё сбрасывает оба фокуса через экран (`parent->vt[31]`);
/// менеджера фокуса у порта нет (ввод идёт через `crate::logic::cursor_manager`), двигается только
/// флаг.
pub fn set_visible(widget: &mut Widget, visible: bool) {
    widget.visible = visible;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::interface::{Screen, BASE_HEIGHT, BASE_WIDTH};

    /// Два виджета, якорённые к двум углам, которые реально использует `GameScreen.txt`, один по
    /// центру и один без якоря.
    const SHEET: &str = "name\ttype\tregion\tlink\tstatic_states\tstatic_image0\tstatic_image1\r\n\
\t\t0,0,640,480\t\t\t\t\r\n\
hud\twidget\t0,400,100,480\tleft_bottom\t\t\t\r\n\
clock\twidget\t600,0,640,40\tright_top\t\t\t\r\n\
box\twidget\t0,0,100,100\tcenter\t\t\t\r\n\
title\twidget\t10,10,50,20\tleft_top\t\t\t\r\n\
still\twidget\t10,30,50,40\t\t\t\t\r\n\
lamp\tstatic\t0,0,10,10\t\t2\ta.tga\tb.tga\r\n";

    fn sheet() -> Screen {
        Screen::parse("GameScreen.txt", SHEET.as_bytes()).expect("parse")
    }

    #[test]
    fn every_one_of_the_eleven_states_names_its_own_shipped_file() {
        assert_eq!(GameScreenState::ALL.len(), 11);
        for (code, state) in GameScreenState::ALL.into_iter().enumerate() {
            assert_eq!(state as i32, code as i32);
            assert_eq!(GameScreenState::from_code(code as i32), Some(state));
        }
        assert_eq!(GameScreenState::None.screen_name(), None);
        assert_eq!(
            GameScreenState::HiddenMovement.screen_name(),
            Some("HiddenMovementScreen")
        );
        assert_eq!(
            GameScreenState::Options.screen_name(),
            Some("OptionsScreen")
        );
        // Каждое ненулевое состояние называет свой файл.
        let mut names: Vec<&str> = GameScreenState::ALL
            .into_iter()
            .filter_map(GameScreenState::screen_name)
            .collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count);
        assert_eq!(count, 10);
        // Вне диапазона — `default` у `switch`.
        assert_eq!(GameScreenState::from_code(11), None);
        assert_eq!(GameScreenState::from_code(-1), None);
    }

    #[test]
    fn the_manager_starts_on_the_bare_hud_and_remembers_what_was_shown() {
        let mut screens = Screens::new();
        assert_eq!(screens.current(), GameScreenState::None);
        assert_eq!(screens.current_name(), None);
        screens.show(GameScreenState::Inventory);
        assert_eq!(screens.current_name(), Some("InventoryScreen"));
        screens.show(GameScreenState::None);
        assert_eq!(screens.current_name(), None);
    }

    /// Колонка флагов [`Screens::open`] по открывателям, точными тройками, а не «камера выключена»:
    /// мутант, переворачивающий один флаг одной строки, не выживет.
    #[test]
    fn every_opener_writes_exactly_the_gates_its_original_writes() {
        // Обычная игра: все три включены.
        let screens = Screens::new();
        assert_eq!(
            screens.gates(),
            Gates {
                world_render: true,
                camera_input: true,
                sound_groups: true
            }
        );

        // `sub_550850` / `sub_550E90` / `sub_550960` берут КАМЕРУ и ничего больше; мир продолжает
        // рисоваться — в этом опровержение `sub_522510`.
        for state in [
            GameScreenState::Inventory,
            GameScreenState::Trade,
            GameScreenState::Journal,
        ] {
            let mut screens = Screens::new();
            screens.open(state);
            assert_eq!(
                screens.gates(),
                Gates {
                    world_render: true,
                    camera_input: false,
                    sound_groups: true
                },
                "{state:?}"
            );
            assert!(
                screens.gates().world_render,
                "{state:?} must NOT stop the world -- `sub_522510` is a camera gate"
            );
        }

        // `sub_5502B0` — единственное место в образе, сбрасывающее `byte_70BC94`.
        let mut curtain = Screens::new();
        curtain.open(GameScreenState::HiddenMovement);
        assert_eq!(
            curtain.gates(),
            Gates {
                world_render: false,
                camera_input: false,
                sound_groups: false
            }
        );

        // `sub_550B40` включает мир и звук ОБРАТНО по пути в экран паники и берёт только камеру.
        let mut panic = Screens::new();
        panic.open(GameScreenState::HiddenMovement);
        panic.open(GameScreenState::Panic);
        assert_eq!(
            panic.gates(),
            Gates {
                world_render: true,
                camera_input: false,
                sound_groups: true
            }
        );

        // Голые открыватели флагов не пишут: что оставил прежний экран, то и остаётся.
        for state in [
            GameScreenState::Options,
            GameScreenState::Description,
            GameScreenState::HeroInfo,
            GameScreenState::Helper,
            GameScreenState::Dialog,
        ] {
            let mut screens = Screens::new();
            screens.open(GameScreenState::Inventory);
            let before = screens.gates();
            screens.open(state);
            assert_eq!(screens.gates(), before, "{state:?} writes no gate");
            assert!(
                !screens.gates().camera_input,
                "{state:?} does not RESTORE the camera either"
            );
        }

        // ...и восстанавливает только `sub_550490`.
        let mut back = Screens::new();
        back.open(GameScreenState::HiddenMovement);
        back.open(GameScreenState::None);
        assert_eq!(back.gates(), Gates::default());
        assert_eq!(back.current(), GameScreenState::None);
    }

    /// `Screens::show` — голый `sub_4816D0` и не трогает флаги, иначе три голых открывателя
    /// перестали бы отличаться от остальных.
    #[test]
    fn show_alone_never_touches_a_gate() {
        let mut screens = Screens::new();
        screens.open(GameScreenState::HiddenMovement);
        let gates = screens.gates();
        screens.show(GameScreenState::None);
        assert_eq!(screens.current(), GameScreenState::None);
        assert_eq!(screens.gates(), gates);
        assert!(!screens.gates().world_render);
    }

    #[test]
    fn the_three_curtain_sound_ids_are_the_originals_own_three() {
        assert_eq!(CURTAIN_SOUND_GROUPS, [3, 5, 2]);
    }

    #[test]
    fn the_anchor_delta_is_against_the_last_applied_size_and_not_the_base() {
        let mut screen = sheet();
        assert_eq!(screen.applied_size, (BASE_WIDTH, BASE_HEIGHT));
        apply_anchors(&mut screen, 1024, 768);
        assert_eq!(screen.applied_size, (1024, 768));
        // dx = 384, dy = 288.
        assert_eq!(
            screen.widget("hud").expect("hud").region.bounds(),
            (0, 688, 100, 768)
        );
        assert_eq!(
            screen.widget("clock").expect("clock").region.bounds(),
            (984, 0, 1024, 40)
        );
        // Повтор при том же размере — не второй сдвиг.
        apply_anchors(&mut screen, 1024, 768);
        assert_eq!(
            screen.widget("hud").expect("hud").region.bounds(),
            (0, 688, 100, 768)
        );
        // ...а возврат к базе возвращает ровно назад.
        apply_anchors(&mut screen, BASE_WIDTH, BASE_HEIGHT);
        assert_eq!(
            screen.widget("hud").expect("hud").region.bounds(),
            (0, 400, 100, 480)
        );
        assert_eq!(
            screen.widget("clock").expect("clock").region.bounds(),
            (600, 0, 640, 40)
        );
    }

    #[test]
    fn left_top_and_no_anchor_both_stay_exactly_where_the_file_put_them() {
        let mut screen = sheet();
        apply_anchors(&mut screen, 1280, 1024);
        assert_eq!(
            screen.widget("title").expect("title").region.bounds(),
            (10, 10, 50, 20),
            "`left_top` is an empty switch branch in the original"
        );
        assert_eq!(
            screen.widget("still").expect("still").region.bounds(),
            (10, 30, 50, 40),
            "an empty `link` is never registered at all"
        );
        // ...и в карте только якорные.
        assert_eq!(screen.anchors.len(), 4);
    }

    #[test]
    fn centring_is_absolute_and_truncates_toward_zero() {
        let mut screen = sheet();
        apply_anchors(&mut screen, 1024, 768);
        // `(1024 - 100) / 2 = 462`, `(768 - 100) / 2 = 334` — АБСОЛЮТНАЯ постановка, не сдвиг.
        assert_eq!(
            screen.widget("box").expect("box").region.bounds(),
            (462, 334, 562, 434)
        );
        // Нечётный экран уже виджета: `-1 / 2` усекается к нулю, а `>> 1` дал бы огромное
        // положительное, как беззнаковый сдвиг.
        let mut narrow = sheet();
        apply_anchors(&mut narrow, 99, 99);
        assert_eq!(
            narrow.widget("box").expect("box").region.bounds(),
            (0, 0, 100, 100)
        );
    }

    #[test]
    fn the_screens_own_region_is_stretched_to_the_whole_device() {
        let mut screen = sheet();
        assert_eq!(screen.sheet.bounds(), (0, 0, 640, 480));
        apply_anchors(&mut screen, 1024, 768);
        assert_eq!(screen.sheet.bounds(), (0, 0, 1024, 768));
        // ...поэтому любая точка окна принадлежит экрану: `Screen::hit_test` первым делом отвергает
        // всё вне листа.
        assert!(screen.sheet.contains(1000, 700));
        // ...и сдвинутый якорем виджет достижим там, где он теперь.
        assert_eq!(
            screen.hit_test(50, 700).map(|widget| widget.name.as_str()),
            Some("hud")
        );
    }

    /// Окно 500x300 из `DialogScreen.txt` с двумя настоящими якорями.
    const WINDOW: &str = "name\ttype\tregion\tlink\timage\r\n\
\t\t0,0,500,300\t\tpictures/interface/DialogScreen/dialog.tga\r\n\
back\tbutton\t418,263,486,291\tright_bottom\t\r\n\
content\ttextbox\t120,25,409,286\tcenter\t\r\n\
portrait\twidget\t5,155,115,284\t\t\r\n";

    fn window() -> Screen {
        Screen::parse("DialogScreen.txt", WINDOW.as_bytes()).expect("parse")
    }

    /// Вложенный экран двигается как ОДНО целое: лист встаёт в середину устройства, а каждый виджет
    /// сохраняет авторское место ВНУТРИ рамки.
    #[test]
    fn a_nested_screen_is_centred_whole_and_nothing_inside_it_moves() {
        let mut screen = window();
        let authored = screen.widget("back").expect("back").region.bounds();
        let origin = center_child_screen(&mut screen, 800, 600);
        // `(800 - 500) / 2`, `(600 - 300) / 2` — тот же абсолютный `MoveTo`, что у виджета `center`.
        assert_eq!(origin, (150, 150));
        assert_eq!(screen.sheet.bounds(), (150, 150, 650, 450));
        assert_eq!(screen.origin(), (150, 150));
        // Регионы хранятся относительно начала, поэтому НИ ОДИН не изменился...
        assert_eq!(
            screen.widget("back").expect("back").region.bounds(),
            authored,
            "the button keeps its place inside the frame"
        );
        // ...и кнопка попадаема ровно там, где рамка её теперь рисует.
        assert_eq!(
            screen
                .hit_test(150 + 450, 150 + 275)
                .map(|widget| widget.name.as_str()),
            Some("back")
        );
        // Левый верх, где окно раньше стояло, теперь ничего не отвечает.
        assert_eq!(screen.hit_test(10, 10).map(|w| w.name.as_str()), None);
        // ...а точка, где стояла кнопка при окне в углу, теперь просто фон окна — тот промах,
        // который игрок получал раньше.
        assert_eq!(
            screen.hit_test(450, 275).map(|w| w.name.as_str()),
            Some("content")
        );
    }

    /// Повтор при том же размере не плывёт: `MoveTo` абсолютен, а оверлей зовёт его каждый кадр.
    #[test]
    fn centring_a_nested_screen_twice_lands_it_in_the_same_place() {
        let mut screen = window();
        let first = center_child_screen(&mut screen, 1600, 1200);
        let bounds = screen.sheet.bounds();
        let second = center_child_screen(&mut screen, 1600, 1200);
        assert_eq!(first, second);
        assert_eq!(screen.sheet.bounds(), bounds);
        // ...а смена размера ставит в НОВУЮ середину, а не дельтой от старой.
        let third = center_child_screen(&mut screen, 800, 600);
        assert_eq!(third, (150, 150));
        assert_eq!(screen.sheet.bounds(), (150, 150, 650, 450));
    }

    /// Окно ШИРЕ устройства: деление усекается к нулю, как у `center` в `apply_anchors`, и лист
    /// встаёт в начало, а не в огромное положительное число беззнакового сдвига.
    #[test]
    fn a_nested_screen_larger_than_the_device_lands_at_the_corner() {
        let mut screen = window();
        assert_eq!(center_child_screen(&mut screen, 499, 299), (0, 0));
        assert_eq!(screen.sheet.bounds(), (0, 0, 500, 300));
    }

    #[test]
    fn a_static_state_is_bounded_by_the_picture_count_and_a_non_static_is_left_alone() {
        let mut screen = sheet();
        let lamp = screen.widget_mut("lamp").expect("lamp");
        assert!(set_static_state(lamp, 1));
        let Body::Static(art) = &lamp.body else {
            panic!("expected a static");
        };
        assert_eq!(art.state, 1);
        // За концом ничего не меняется.
        assert!(!set_static_state(lamp, 2));
        let Body::Static(art) = &lamp.body else {
            panic!("expected a static");
        };
        assert_eq!(art.state, 1);
        // То же состояние снова — не изменение.
        assert!(!set_static_state(lamp, 1));

        let hud = screen.widget_mut("hud").expect("hud");
        assert!(!set_static_state(hud, 0));
    }

    #[test]
    fn visibility_is_the_plain_flag() {
        let mut screen = sheet();
        let hud = screen.widget_mut("hud").expect("hud");
        assert!(hud.visible);
        set_visible(hud, false);
        assert!(!hud.visible);
        // ...а невидимый виджет перестаёт отвечать на попадание, как требует слот 8.
        assert_eq!(
            screen.hit_test(50, 450).map(|widget| widget.name.as_str()),
            None
        );
    }
}
