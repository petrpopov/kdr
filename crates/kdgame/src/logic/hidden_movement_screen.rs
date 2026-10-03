//! ЗАНАВЕС скрытого движения: `HiddenMovementScreen` и автомат форм, который его поднимает и опускает.
//!
//! [`super::hidden_movement`] — маска камеры («можно ли смотреть на это тело»); этот модуль — другая, независимая половина: пока ходит компьютерная сторона, движок **целиком закрывает картинку мира** и
//! показывает полноэкранный фон с полосой прогресса. Они встречаются лишь тем, что живут внутри чужого хода.
//!
//! # Игрок мир не видит вовсе
//!
//! Слот отрисовки `HiddenMovementScreen` (слот 15, `sub_474CC0`, `0x474CC0`) дизассемблирован по `0x474CC0..0x474D10`; первое его действие, до любой отрисовки, — `Clear` устройства:
//!
//! ```text
//! mov  eax,[esi]; call [eax+0x48]      ; slot 18 = isVisible; nothing happens when it is 0
//! cmp  byte ptr [0x70D3CA], 0
//! jne  .only_bar
//! call 0x492910                        ; the device
//! push 0 / 1.0f / 0 / 1 / 0 / 0        ; Clear(dwCount=0, lpRects=0, dwFlags=1 /*TARGET*/,
//! push a2; mov ecx,esi; call 0x4BB4A0  ;       dwColor=0, dvZ=1.0f, dwStencil=0), Dialog::render
//! .only_bar:
//! mov  ecx,[esi+0x5C]; jmp [[ecx]+0x3C]   ; slot 15 of the clip widget -- the bar, always
//! ```
//!
//! Это сильнее старой заметки «камера не следует за скрытым ходом»: следовать не за чем. `1065353216 = 0x3F800000` — `1.0f`, глубина `Clear` D3D7.
//! `byte_70D3CA` — BSS, по умолчанию `0`, пишется в одном месте: `sub_46A8C0`, консольная команда **`hm <arg>`** (`byte_70D3CA = (arg == "0")`). Это отладочный переключатель, не пункт меню: с ним мир виден и поверх рисуется только полоса ([`FormMgr::set_bar_only`]).
//!
//! # Полоса — ОБЁРТКА-ОБРЕЗКА, не растянутая картинка
//!
//! Конструктор (`sub_473E10`, `0x473E10`) вынимает строку `progress` из списка детей диалога, создаёт новый `Widget("progress")` (`operator new(0x40)`), делает его ребёнком `background`, а исходную строку ребёнком ЕГО, и запоминает полную ширину обёртки.
//! Картинка не двигается и не масштабируется, режется ширина обёртки (`sub_475000`, [`HiddenMovementScreen::set_progress`]).
//!
//! # Поставляемые аномалии, воспроизведённые, а не починенные
//!
//! * **13 колонок картинок, `static_states = 12`.** `sub_48BA10` читает `static_image0..n-1` с `n = atoi(static_states)`, так что тринадцатая (снова `back_e0`) не грузится; `half` в обоих случаях 6. На диске ВОСЕМЬ различных файлов, пять записей таблицы повторы;
//! * **«Гражданская» половина не гражданская.** `pick_backdrop` делит набор пополам по `half`, а добивка кладёт `back_e`/`back_e0` в нижнюю половину, так что гражданская ветка раз из трёх показывает вражеский фон: дефект данных, порт воспроизводит список и деление;
//! * **`HMForm` читает байт, который конструкторы не инициализируют.** Объект — `operator new(0x10)`, и три встроенных конструктора пишут три поля (`0x55120D..0x551221`: vptr, `next_time = 0`, `period = 3.0f`). `HMForm::tick` (`0x54F740`) каждые три секунды делает `movzx eax, byte [ecx+0xC]` и им подтверждает занавес.
//!
//!   Писатель этого байта — [`FormMgr::set_camera_take`] ≙ слот 3 `CameraDeviceImp` (`sub_54F3C0`, `0x54F3C0`), и только из-за него занавес вообще опускается посреди хода компьютера: наблюдаемая активность его опускает, её конец возвращает. Чтение «байт константа, которую мы выбираем» оставляло порт
//!   рисующим фон поверх каждой активности, которую он только что решил показать. Инициализация конструктора `true` верна: `on_enter` обнуляет `next_time`, первый тик хода должен ПОДТВЕРДИТЬ занавес, а не отменить. Только окно до первого захвата камеры читает настоящий мусор кучи в оригинале.

use super::interface::{Body, Region, Screen};
use super::screens::{apply_anchors, set_static_state, GameScreenState, Screens};
use crate::level::ui::{intersect, screen_assets, Rect, ScreenAssets, UiBuilder};

/// Строка фона `Scripts/interface/HiddenMovementScreen.txt`: `static`, `0,0,640,480`, `link=center`, тринадцать колонок `static_image`.
pub const BACKGROUND: &str = "background";

/// Строка полосы: `static`, `172,437,625,452`, одна картинка.
pub const PROGRESS: &str = "progress";

/// Собственный период подтверждения `HMForm`: `mov dword ptr [esi+8], 0x40400000` по `0x551219`, `3.0f`.
pub const HM_PERIOD: f32 = 3.0;

/// Код стороны, ход которой показывает ВЕРХНЮЮ половину набора фонов (`HMForm::on_event`, `0x54FAE0`).
pub const SIDE_ENEMY: i32 = 2;

/// Код стороны, ход которой показывает НИЖНЮЮ половину.
pub const SIDE_CIVILIAN: i32 = 8;

/// Арифметика индекса внутри `HiddenMovementScreen::pick_backdrop` (`sub_474D10`, `0x474D10`), дизассемблер `0x474D10..0x474D57`:
///
/// ```text
/// a2 == 1:  esi = [edi+0x64]; call rand; cdq; idiv esi; edx += esi   ; the UPPER half
/// a2 == 0:  call rand; cdq; idiv [edi+0x64]                          ; the LOWER half
/// otherwise: nothing at all -- neither branch is taken
/// ```
///
/// Три детали, которые прозой отчёта и дизассемблером решены вместе: аргумент `1` — верхняя половина, `0` нижняя (не наоборот); деление `idiv`, берётся ОСТАТОК `edx`; а `+ half` идёт после, так что половины не пересекаются при любой выборке.
/// `None` для `half == 0`: собственное деление на ноль оригинала, порт отказывает, а не падает (фон без картинок всё равно нечего показать).
#[must_use]
pub fn backdrop_index(half: usize, draw: u32, upper_half: bool) -> Option<usize> {
    if half == 0 {
        return None;
    }
    let index = draw as usize % half;
    Some(if upper_half { index + half } else { index })
}

/// ≙ `HiddenMovementScreen` (vtable `0x687484`), как его оставляет конструктор `sub_473E10` (`0x473E10`): строит экран из `HiddenMovementScreen.txt`, вынимает строку `progress` из детей диалога, оборачивает её в обрезающий виджет
/// под `background`, запоминает полную ширину обёртки и половину числа фонов.
///
/// Имена полей по смещениям оригинала: [`Self::bar`] `this[22]` (`+0x58`), [`Self::clip`] `this[23]` (`+0x5C`), [`Self::full_width`] `this[24]` (`+0x60`), [`Self::half`] `this[25]` (`+0x64`).
/// [`Self::bar`] и [`Self::clip`] хранятся в пикселях, ЛОКАЛЬНЫХ для `background`: у оригинала оба потомки `background`, а `Widget::RecalcAbsolute` (слот 38, `sub_4BAE00`) при отрисовке прибавляет накопленное смещение родителя. Вложение несущее:
/// у `background` `link=center`, и в окне больше 640x480 полоса обязана ехать вместе с ним.
#[derive(Debug, Clone, PartialEq)]
pub struct HiddenMovementScreen {
    /// Лист с уже удалённым `progress`: только `background`.
    pub screen: Screen,
    /// Картинка полосы (`static_image0` строки `progress`).
    bar_image: Option<String>,
    /// `this[22]`: где эта картинка стоит в локальных пикселях `background`; не двигается.
    bar: Region,
    /// `this[23]`: обрезающая обёртка, чей ПРАВЫЙ край двигает [`Self::set_progress`].
    clip: Region,
    /// `this[24]`: `x2 - x1` обёртки как задано, 453 в поставляемом листе.
    full_width: i32,
    /// `this[25]`: `(int)(n * 0.5f)` по числу картинок фона, 6 в поставляемом листе.
    half: usize,
    /// Байт `+20`, который пишет `Widget::SetVisible` (слот 17, `sub_4BB5B0`) и первым проверяет слот 15.
    visible: bool,
}

impl HiddenMovementScreen {
    /// ≙ `HiddenMovementScreen::HiddenMovementScreen` (`sub_473E10`, `0x473E10`): собрать занавес из разобранного листа. Удаление `sub_4BB410` по имени воспроизведено буквально: строка уходит из детей диалога,
    /// `Dialog::render` её больше не рисует, и это делает только явный вызов слота 15 в конце `sub_474CC0`.
    #[must_use]
    pub fn new(mut screen: Screen) -> HiddenMovementScreen {
        let (bar_image, bar) = match screen
            .widgets
            .iter()
            .position(|widget| widget.name == PROGRESS)
        {
            Some(at) => {
                let widget = screen.widgets.remove(at);
                screen.anchors.retain(|(name, _)| name != PROGRESS);
                let image = match &widget.body {
                    Body::Static(art) => art.images.first().cloned(),
                    _ => widget.image.clone(),
                };
                (image.filter(|path| !path.is_empty()), widget.region)
            }
            None => (None, Region::default()),
        };
        // `(int)(n * 0.5f)` по картинкам, которые фон реально ЗАГРУЗИЛ: у поставляемого листа это 12 (`static_states`), а не 13 заполненных колонок (док модуля).
        let half = match screen.widget(BACKGROUND).map(|widget| &widget.body) {
            Some(Body::Static(art)) => (art.images.len() as f32 * 0.5) as usize,
            _ => 0,
        };
        let full_width = bar.width();
        HiddenMovementScreen {
            screen,
            bar_image,
            clip: bar.clone(),
            bar,
            full_width,
            half,
            // Конструктор `Widget` оставляет флаг взведённым; `HMForm::on_enter` всё равно его подтверждает.
            visible: true,
        }
    }

    /// ≙ `Dialog::ApplyAnchors` (слот 40, `sub_45CC10`) на этом экране: у `background` `link=center`, и это центрирует фон 640x480 в большем окне. Приращение, как у других вызывающих: звать каждый кадр ничего не стоит.
    pub fn layout(&mut self, width: i32, height: i32) {
        apply_anchors(&mut self.screen, width, height);
    }

    /// ≙ `HiddenMovementScreen::pick_backdrop` (`sub_474D10`, `0x474D10`): выбрать фон из верхней или нижней половины набора и показать.
    ///
    /// Арифметика индекса — [`backdrop_index`], которую золотая таблица `oracle/gold/hm_backdrop_index.tsv` сверяет с байтами оригинала; здесь она обёрнута в отрисовку и `Static::SetState` (`sub_4BC060`). Жребий тот же, что у оригинала:
    /// `sub_474D10` зовёт CRT-`rand()` через IAT `0x681248`, порт зовёт ОБЩИЙ `rand()` ([`crate::logic::rng::crt_rand_below`]), а не собственный поток [`Lehmer`]. Возвращает выбранный индекс.
    pub fn pick_backdrop(&mut self, upper_half: bool) -> Option<usize> {
        if self.half == 0 {
            return None;
        }
        let draw = crate::logic::rng::crt_rand_below(self.half as u32);
        let index = backdrop_index(self.half, draw, upper_half)?;
        let widget = self.screen.widget_mut(BACKGROUND)?;
        set_static_state(widget, index);
        Some(index)
    }

    /// ≙ `HiddenMovementScreen::set_progress` (`sub_475000`, `0x475000`): полоса — `f` её полной ширины.
    ///
    /// ```text
    /// x2 = (int)( (float)this[24] * f + (float)x1 )
    /// this[23]->setRegion(x1, y1, x2, y2)      ; sub_4BA8C0
    /// ```
    ///
    /// Умножение идёт ДО прибавления `x1`, усечение — один `(int)(float)` в конце (`x1` точное целое, так что «`(int)(w*f) + x1`» то же значение). Двигается только ПРАВЫЙ край; картинка внутри нет.
    pub fn set_progress(&mut self, fraction: f32) {
        let (x1, y1, _, y2) = self.clip.bounds();
        let x2 = (self.full_width as f32 * fraction + x1 as f32) as i32;
        self.clip = Region::rect(x1, y1, x2, y2);
    }

    /// ≙ `Widget::SetVisible` слот 17 (`sub_4BB5B0`, `0x4BB5B0`) на самом экране: байт `+20`, который слот 15 проверяет до отрисовки.
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// ≙ слот 18 (`sub_62B300`: `return this[20]`).
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// `this[25]`: сколько картинок держит каждая половина набора фонов.
    #[must_use]
    pub fn half(&self) -> usize {
        self.half
    }

    /// `this[24]`: авторская ширина обёртки, знаменатель любого измерения полосы.
    #[must_use]
    pub fn full_width(&self) -> i32 {
        self.full_width
    }

    /// ТЕКУЩИЙ бокс обёртки в локальных пикселях `background`: `(left, top, right, bottom)`, правый край там, где его оставил [`Self::set_progress`].
    #[must_use]
    pub fn bar_clip(&self) -> (i32, i32, i32, i32) {
        self.clip.bounds()
    }

    /// Какой фон показан (`this[19]` самого `Static::SetState`).
    #[must_use]
    pub fn backdrop_state(&self) -> Option<usize> {
        match self.screen.widget(BACKGROUND).map(|widget| &widget.body) {
            Some(Body::Static(art)) => Some(art.state),
            _ => None,
        }
    }

    /// Где сейчас стоит `background`, на чём висят и полоса, и её обёртка.
    #[must_use]
    fn background_origin(&self) -> (i32, i32) {
        let (origin_x, origin_y) = self.screen.origin();
        match self.screen.widget(BACKGROUND) {
            Some(widget) => {
                let (left, top, _, _) = widget.region.bounds();
                (left + origin_x, top + origin_y)
            }
            None => (origin_x, origin_y),
        }
    }

    /// Все картинки экрана для загрузчика: тринадцать колонок фона и полоса.
    #[must_use]
    pub fn assets(&self) -> ScreenAssets {
        let mut assets = screen_assets(&self.screen);
        if let Some(image) = self.bar_image.as_deref() {
            assets.pictures.insert(image.to_owned());
        }
        assets
    }

    /// ≙ слот 15 (`sub_474CC0`, `0x474CC0`) без `Clear`, который вызов УСТРОЙСТВА и принадлежит рендереру ([`crate::level::gpu::GpuLevel::set_curtain`]).
    /// `bar_only` — `byte_70D3CA`, переключатель консольной команды `hm`: при нём фон и `Clear` пропускаются, поверх живого мира рисуется только полоса. Полоса рисуется на ОБЕИХ дорожках: оригинал проваливается в `.only_bar`.
    pub fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect, bar_only: bool) {
        if !self.visible {
            return;
        }
        if !bar_only {
            builder.screen(&self.screen, clip);
        }
        let Some(image) = self.bar_image.as_deref() else {
            return;
        };
        let (offset_x, offset_y) = self.background_origin();
        let (cl, ct, cr, cb) = self.clip.bounds();
        let wrapper = intersect(
            clip,
            [cl + offset_x, ct + offset_y, cr + offset_x, cb + offset_y],
        );
        let (bar_x, bar_y, _, _) = self.bar.bounds();
        builder.picture(image, bar_x + offset_x, bar_y + offset_y, wrapper);
    }
}

/// ≙ `HMForm` (vtable `0x692B50`), весь 16-байтный объект: `{ vptr, next_time: f32, period: f32 = 3.0, flag: u8 }`; последнее поле — поставляемый дефект из дока модуля.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HmForm {
    /// `+4`. Обнуляется конструктором и снова `on_enter`, так что первый тик срабатывает сразу.
    next_time: f32,
    /// `+8`. `3.0f`, пишут все три встроенных конструктора.
    period: f32,
    /// `+0xC`. **Оригинал не пишет никогда**; здесь `true` (док модуля).
    flag: bool,
}

impl Default for HmForm {
    fn default() -> HmForm {
        HmForm {
            next_time: 0.0,
            period: HM_PERIOD,
            flag: true,
        }
    }
}

/// Какой из семи слотов `FormMgr` — текущая форма. Моделируются только две, до которых доходит этот блок; `ShopForm`, `PanicForm`, `JournalForm` и `InventoryForm` относятся к другим блокам.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Form {
    /// До первого хода: `mgr[0]` пуст.
    #[default]
    None,
    /// `mgr[4]`, `logic_forms_game`.
    Game,
    /// `mgr[2]`, `logic_forms_hidden_movement`.
    HiddenMovement,
}

/// ≙ `FormMgr` (ctor `sub_54F5D0`, синглтон `dword_70FDE0`), суженный до двух форм этого блока и владеющий занавесом, которым управляет. Менеджер оригинала держит семь указателей форм и ничего больше, экран живёт в синглтоне `Screens`
/// (`sub_482490`); здесь менеджер владеет им, потому что реестра экранов у порта нет (`crate::logic::screens::Screens` — слово состояния, не контейнер).
#[derive(Debug, Clone, PartialEq)]
pub struct FormMgr {
    current: Form,
    hm: HmForm,
    screen: Option<HiddenMovementScreen>,
    /// `byte_70D3CA`: консольная команда `hm` (`sub_46A8C0`), см. док модуля.
    bar_only: bool,
}

impl FormMgr {
    /// Менеджер как его оставляет `sub_54FDD0`: текущей формы нет, занавес построен и простаивает.
    #[must_use]
    pub fn new(screen: Option<HiddenMovementScreen>) -> FormMgr {
        FormMgr {
            current: Form::None,
            hm: HmForm::default(),
            screen,
            bar_only: false,
        }
    }

    #[must_use]
    pub fn current(&self) -> Form {
        self.current
    }

    #[must_use]
    pub fn screen(&self) -> Option<&HiddenMovementScreen> {
        self.screen.as_ref()
    }

    #[must_use]
    pub fn screen_mut(&mut self) -> Option<&mut HiddenMovementScreen> {
        self.screen.as_mut()
    }

    /// `byte_70D3CA`: рисовать только полосу, мир оставить видимым. У оригинала вызывает консольная команда `hm 0`; консоли у порта нет, шов — отладочный сеттер.
    pub fn set_bar_only(&mut self, bar_only: bool) {
        self.bar_only = bar_only;
    }

    #[must_use]
    pub fn bar_only(&self) -> bool {
        self.bar_only
    }

    /// ≙ `FormMgr::enter_hm` (`sub_550550`, `0x550550`): ход компьютерной стороны начался. `*mgr = mgr[2]`, свежий `HMForm` (`operator new(0x10)`), затем его `on_enter` и `on_event(&side)` подряд. Оригинал ещё рассылает событие `0xE` с payload `3`, у порта шины для него нет.
    pub fn enter_hm(&mut self, side: i32, screens: &mut Screens) {
        self.current = Form::HiddenMovement;
        self.hm = HmForm::default();
        self.hm_on_enter(screens);
        self.hm_on_event(side);
    }

    /// ≙ `HMForm::on_enter`, слот 1 (`sub_5502B0`, `0x5502B0`): звук вниз, занавес вверх, таймер взведён, `Screens::show(8)`.
    fn hm_on_enter(&mut self, screens: &mut Screens) {
        self.curtain_sound(true, screens);
        if let Some(screen) = self.screen.as_mut() {
            screen.set_visible(true);
        }
        self.hm.next_time = 0.0;
        // `open`, а не `show`: `sub_550550` по пути заодно снимает ворота камеры (`sub_522510(0)`), и вернуть их умеет только открывашка возврата в игру.
        screens.open(GameScreenState::HiddenMovement);
    }

    /// ≙ `HMForm::on_event`, слот 4 (`sub_54FAE0`, `0x54FAE0`): код стороны выбирает, из КАКОЙ половины набора берётся фон; любой другой код не делает ничего.
    fn hm_on_event(&mut self, side: i32) {
        let upper = match side {
            SIDE_ENEMY => true,
            SIDE_CIVILIAN => false,
            _ => return,
        };
        if let Some(screen) = self.screen.as_mut() {
            screen.pick_backdrop(upper);
        }
    }

    /// ≙ `FormMgr::enter_game` (`sub_550490`, `0x550490`): ход снова игрока.
    ///
    /// Функция берёт `int` и **никогда не читает** (в декомпиляции): всегда переключает на `mgr[4]`, `GameForm`; `sub_550490(mgr, 1)` и `sub_550490(0)` одно и то же, а вызывающий, читающий аргумент как индекс формы,
    /// строит автомат, которого нет (отчёт §6, опровержение 5). Параметра нет. `GameForm::on_enter` опускает занавес: `sub_4816D0` зовётся из неё (`sub_54F7A0`/`sub_54F8F0`/`sub_54FBC0`/`sub_5502B0` — четыре точки входа форм в списке вызывающих) со
    /// состоянием `0`, веткой «снять всё».
    pub fn enter_game(&mut self, screens: &mut Screens) {
        self.current = Form::Game;
        self.curtain_sound(false, screens);
        // `sub_550490` ещё возвращает ворота камеры: единственная открывашка, которая что-либо возвращает; занавес, отнявший камеру, должен вернуть её, даже когда собственная охрана порта ниже решает, что состояние экрана уже верно.
        screens.set_camera_input(true);
        if screens.current() == GameScreenState::HiddenMovement {
            screens.show(GameScreenState::None);
        }
    }

    /// ≙ слот 3 `CameraDeviceImp` (`sub_54F3C0`, `0x54F3C0`): **единственный писатель байта `HMForm::flag` (`+0xC`) и причина, по которой занавес вообще опускается посреди хода.** Дизассемблер `0x54F465`:
    ///
    /// ```text
    /// cmp byte ptr [ebp+8], 0   ; the argument: "a camera take is running"
    /// sete al                   ; al = (arg == 0)
    /// mov byte ptr [esi+0Ch], al
    /// test al, al
    /// jne  skip
    /// mov dword ptr [esi+4], 0  ; only when arg != 0: re-arm the timer to fire at once
    /// ```
    ///
    /// Начало захвата пишет `flag = false` **и** обнуляет `next_time`, так что следующий же [`Self::pump`] опускает занавес сразу; конец пишет `flag = true` и таймер не трогает, занавес возвращается не позже чем через [`HM_PERIOD`]
    /// (хвостовой период оригинала: мир остаётся виден до трёх секунд после конца наблюдаемой активности). Без писателя `flag` держал бы значение конструктора `true` весь ход компьютера и `set_world_render(false)` держался бы с ним:
    /// каждое решение «эту активность показать» оказывалось невидимым; значение конструктора верно (`on_enter` обнуляет таймер).
    /// Оригинал доходит сюда через `AIUtilsDetail::EntityTake`/`DamageTake`; рёбер вызова в корпусе нет (диспетчер через слот vtable), и у `sub_54F3C0` ноль прямых вызывающих.
    pub fn set_camera_take(&mut self, taking: bool) {
        self.hm.flag = !taking;
        if taking {
            self.hm.next_time = 0.0;
        }
    }

    /// ≙ `FormMgr::set_progress` (`sub_5511D0`, `0x5511D0`): доходит до полосы, только пока ТЕКУЩАЯ форма скрытого движения (`if (*mgr == mgr[2])`).
    pub fn set_progress(&mut self, fraction: f32) {
        if self.current != Form::HiddenMovement {
            return;
        }
        if let Some(screen) = self.screen.as_mut() {
            screen.set_progress(fraction);
        }
    }

    /// ≙ `FormMgr::pump` (`sub_54F6E0`, `0x54F6E0`) в той мере, в какой её достигает блок: тикнуть текущую форму раз в кадр. Половина ожидающей формы (тик как предикат готовности, затем `on_enter`) у порта не нужна, форм-ожидающих нет.
    pub fn pump(&mut self, now: f32, screens: &mut Screens) {
        if self.current != Form::HiddenMovement {
            return;
        }
        self.hm_tick(now, screens);
    }

    /// ≙ `HMForm::tick`, слот 2 (`sub_54F740`, `0x54F740`):
    ///
    /// ```text
    /// movss xmm0,[ecx+4]; movss xmm1,[0x70D960]; comiss xmm0,xmm1; ja ret
    /// movss xmm0,[ecx+8]; movzx eax, byte [ecx+0xC]; addss xmm0,xmm1
    /// push eax; movss [ecx+4],xmm0; call 0x54F490
    /// ```
    ///
    /// Сравнение `next_time > now → return`, обнулённый таймер срабатывает в первом кадре. Пушится неинициализированный байт (док модуля).
    fn hm_tick(&mut self, now: f32, screens: &mut Screens) {
        if self.hm.next_time > now {
            return;
        }
        self.hm.next_time = now + self.hm.period;
        let flag = self.hm.flag;
        self.set_curtain(flag, screens);
    }

    /// ≙ `sub_54F490` (`0x54F490`): весь занавес одним вызовом: флаг мира, три звуковых канала и видимость самого экрана.
    fn set_curtain(&mut self, visible: bool, screens: &mut Screens) {
        self.curtain_sound(visible, screens);
        if let Some(screen) = self.screen.as_mut() {
            screen.set_visible(visible);
        }
    }

    /// Пара `sub_522560(v == 0)` / `sub_522520(v == 0)`, общая у трёх мест вызова. `sub_522520(x)` пересылает `vt[13](id, x == 0)` для трёх id [`crate::logic::screens::CURTAIN_SOUND_GROUPS`], так что поднятый занавес глушит все три;
    /// `sub_522560(x)` пишет `byte_70BC94 = x`, ОБРАТНОЕ занавесу. Оба глобала живут в [`Screens::gates`], а не во второй копии здесь: оригинал пишет ОДИН глобал из двух мест (этот тик и открывашка сессии `sub_5502B0`), две копии разошлись бы при первом моргании занавеса.
    /// `byte_70BC94`: по сканированию образа четыре ссылки на литерал, единственный потребитель — 3D-блок `sub_4034F0`, кадр, который открывает профайлер-скоуп `"game.render"`.
    fn curtain_sound(&mut self, curtained: bool, screens: &mut Screens) {
        screens.set_world_render(!curtained);
        screens.set_sound_groups(!curtained);
    }

    /// Занавес на кадре сейчас? Обе половины гейта слота 15: у менеджера экранов поднято состояние `8` (`sub_4816D0`) и байт `+20` экрана взведён.
    #[must_use]
    pub fn curtain_up(&self, screens: Screens) -> bool {
        screens.current() == GameScreenState::HiddenMovement
            && self
                .screen
                .as_ref()
                .is_some_and(HiddenMovementScreen::is_visible)
    }

    /// Нужно ли вычернить кадр под занавесом? `false` в режиме `hm 0`, где оригинал пропускает `Clear` и оставляет мир видимым.
    #[must_use]
    pub fn clears_the_frame(&self, screens: Screens) -> bool {
        self.curtain_up(screens) && !self.bar_only
    }

    /// ≙ слот 15 (`sub_474CC0`), когда её `Clear` поднят в рендерер.
    pub fn draw(&self, screens: Screens, builder: &mut UiBuilder<'_>, clip: Rect) {
        if !self.curtain_up(screens) {
            return;
        }
        if let Some(screen) = self.screen.as_ref() {
            screen.draw(builder, clip, self.bar_only);
        }
    }

    /// Привязать занавес к текущему видеорежиму ([`HiddenMovementScreen::layout`]).
    pub fn layout(&mut self, width: i32, height: i32) {
        if let Some(screen) = self.screen.as_mut() {
            screen.layout(width, height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::ui::{UiResources, PLAIN};
    use crate::logic::interface::Screen;

    /// Поставляемый лист в миниатюре: те же две строки, регионы, `link` и фон из шести картинок, чтобы `half` был 3 и половины различались по имени.
    const SHEET: &str = "name\ttype\tregion\tlink\tstatic_states\tstatic_image0\tstatic_image1\t\
static_image2\tstatic_image3\tstatic_image4\tstatic_image5\r\n\
\t\t0,0,640,480\t\t\t\t\t\t\t\t\r\n\
background\tstatic\t0,0,640,480\tcenter\t6\tc0.tga\tc1.tga\tc2.tga\te0.tga\te1.tga\te2.tga\r\n\
progress\tstatic\t172,437,625,452\t\t1\tbar.tga\t\t\t\t\t\r\n";

    fn curtain() -> HiddenMovementScreen {
        HiddenMovementScreen::new(
            Screen::parse("HiddenMovementScreen.txt", SHEET.as_bytes()).expect("parse"),
        )
    }

    #[test]
    fn the_constructor_pulls_the_bar_out_of_the_dialog_and_remembers_its_width() {
        let screen = curtain();
        // `sub_4BB410`: строка ушла из списка детей, `Dialog::render` её не нарисует.
        assert_eq!(screen.screen.widgets.len(), 1);
        assert_eq!(screen.screen.widgets[0].name, BACKGROUND);
        assert!(screen.screen.widget(PROGRESS).is_none());
        // `this[24]` = 625 - 172.
        assert_eq!(screen.full_width(), 453);
        // `this[25]` = (int)(6 * 0.5f).
        assert_eq!(screen.half(), 3);
        // `this[23]` начинается как собственный бокс полосы: полная полоса, пока её не обрежут.
        assert_eq!(screen.bar_clip(), (172, 437, 625, 452));
        assert!(screen.is_visible());
    }

    #[test]
    fn the_shipped_half_is_the_picture_count_divided_by_two_and_truncated() {
        // 13 заполненных колонок, но `static_states = 12`: грузится двенадцать, `half` шесть, и те же шесть при любом, поэтому аномалия деление не двигает.
        for (states, expected) in [(12usize, 6usize), (13, 6), (1, 0), (7, 3)] {
            let columns: String = (0..states).map(|index| format!("\tp{index}.tga")).collect();
            let header: String = (0..states)
                .map(|index| format!("\tstatic_image{index}"))
                .collect();
            let sheet = format!(
                "name\ttype\tregion\tstatic_states{header}\r\n\t\t0,0,640,480\t\r\n\
background\tstatic\t0,0,640,480\t{states}{columns}\r\n"
            );
            let screen =
                HiddenMovementScreen::new(Screen::parse("H.txt", sheet.as_bytes()).expect("parse"));
            assert_eq!(screen.half(), expected, "{states} pictures");
        }
    }

    #[test]
    fn the_bar_is_exactly_the_fraction_of_its_full_width() {
        let mut screen = curtain();
        // Измерено: x2 - x1 равно trunc(453 * f) для любого f.
        for fraction in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            screen.set_progress(fraction);
            let (left, top, right, bottom) = screen.bar_clip();
            assert_eq!(left, 172);
            assert_eq!((top, bottom), (437, 452));
            assert_eq!(right - left, (453.0f32 * fraction) as i32, "f = {fraction}");
        }
        // Нулевая доля — ПУСТОЙ бокс, не пиксельная щепка.
        screen.set_progress(0.0);
        assert_eq!(screen.bar_clip(), (172, 437, 172, 452));
        // ...а полная — ровно исходный бокс.
        screen.set_progress(1.0);
        assert_eq!(screen.bar_clip(), (172, 437, 625, 452));
        // Повторная установка не накапливается: формула абсолютная, от `x1` и ПОЛНОЙ ширины.
        screen.set_progress(0.5);
        screen.set_progress(0.5);
        assert_eq!(screen.bar_clip().2, 172 + 226);
    }

    #[test]
    fn the_two_halves_of_the_backdrop_set_are_disjoint_and_the_upper_one_is_offset_by_half() {
        let mut screen = curtain();
        crate::logic::rng::crt_srand(1);
        let mut lower = Vec::new();
        let mut upper = Vec::new();
        for _ in 0..64 {
            lower.push(screen.pick_backdrop(false).expect("a pick"));
            upper.push(screen.pick_backdrop(true).expect("a pick"));
        }
        assert!(lower.iter().all(|index| *index < 3), "{lower:?}");
        assert!(
            upper.iter().all(|index| (3..6).contains(index)),
            "{upper:?}"
        );
        // ...и состояние реально сдвинулось на виджете, а не только в возврате.
        let last = screen.pick_backdrop(true).expect("a pick");
        assert_eq!(screen.backdrop_state(), Some(last));
    }

    #[test]
    fn a_backdrop_with_no_pictures_picks_nothing_rather_than_dividing_by_zero() {
        let sheet = "name\ttype\tregion\r\n\t\t0,0,640,480\r\nbackground\twidget\t0,0,640,480\r\n";
        let mut screen =
            HiddenMovementScreen::new(Screen::parse("H.txt", sheet.as_bytes()).expect("parse"));
        assert_eq!(screen.half(), 0);
        assert_eq!(screen.pick_backdrop(true), None);
    }

    #[test]
    fn the_bar_travels_with_the_centred_backdrop() {
        let mut screen = curtain();
        screen.layout(1280, 720);
        // `link=center`: (1280 - 640) / 2, (720 - 480) / 2.
        assert_eq!(
            screen
                .screen
                .widget(BACKGROUND)
                .expect("bg")
                .region
                .bounds(),
            (320, 120, 960, 600)
        );
        let resources = UiResources::new();
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        // Ничего не загружено и не нарисовано, но обе картинки были ЗАПРОШЕНЫ в местах, куда их ставит вложение.
        assert_eq!(builder.missing(), ["bar.tga", "c0.tga"]);
    }

    #[test]
    fn the_curtain_draws_the_backdrop_then_the_bar_clipped_to_the_fraction() {
        let mut screen = curtain();
        screen.layout(1280, 720);
        screen.set_progress(0.5);
        let mut resources = UiResources::new();
        resources.insert_picture("c0.tga", picture(640, 480));
        resources.insert_picture("bar.tga", picture(453, 15));
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        let frame = builder.finish();
        assert_eq!(frame.counts(), (2, 0));
        // Фон по центру.
        assert_eq!(frame.quads[0].dst, [320, 120, 960, 600]);
        assert_eq!(frame.quads[0].color, PLAIN);
        // Полоса: на 320+172, 120+437, ОБРЕЗАНА до trunc(453 * 0.5) = 226 пикселей ширины...
        assert_eq!(frame.quads[1].dst, [492, 557, 492 + 226, 572]);
        // ...и источник двигается вместе с обрезкой: картинка не сжата в обрубок.
        assert_eq!(frame.quads[1].src, [0, 0, 226, 15]);

        // Пустая полоса не рисует квада вовсе: обёртка — пустой прямоугольник.
        screen.set_progress(0.0);
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        assert_eq!(builder.finish().counts(), (1, 0));
    }

    #[test]
    fn an_invisible_curtain_draws_nothing_and_bar_only_skips_the_backdrop() {
        let mut screen = curtain();
        screen.layout(1280, 720);
        screen.set_progress(1.0);
        let mut resources = UiResources::new();
        resources.insert_picture("c0.tga", picture(640, 480));
        resources.insert_picture("bar.tga", picture(453, 15));

        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], true);
        assert_eq!(
            builder.finish().counts(),
            (1, 0),
            "`hm 0` leaves the world visible and draws the bar alone"
        );

        screen.set_visible(false);
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        assert!(
            builder.finish().is_empty(),
            "slot 15 returns before anything is drawn when the +20 byte is clear"
        );
    }

    fn picture(width: u32, height: u32) -> crate::level::assets::DecodedTexture {
        crate::level::assets::DecodedTexture::new(
            width,
            height,
            vec![0x80; (width * height * 4) as usize],
        )
        .expect("texture")
    }

    fn manager() -> (FormMgr, Screens) {
        (FormMgr::new(Some(curtain())), Screens::new())
    }

    /// Смысл всей машинерии занавеса: наблюдаемая активность возвращает мир, и он остаётся виден остаток периода после её конца. Без писателя `HMForm+0xC` занавес стоял бы весь ход компьютера, и тест падает, как только писатель убирают.
    #[test]
    fn a_camera_take_drops_the_curtain_and_its_end_gives_the_curtain_back() {
        let (mut forms, mut screens) = manager();
        forms.enter_hm(SIDE_ENEMY, &mut screens);
        assert!(
            forms.curtain_up(screens),
            "the turn opens behind the curtain"
        );
        assert!(!screens.gates().world_render, "and the world is not drawn");

        // ≙ `sub_54F3C0(1, entity)`: `flag = false` И `next_time = 0`, так что следующий pump сразу опускает занавес, а не ждёт период.
        forms.set_camera_take(true);
        forms.pump(0.1, &mut screens);
        assert!(
            !forms.curtain_up(screens),
            "a take must take the curtain down on the first pump, not after HM_PERIOD"
        );
        assert!(
            screens.gates().world_render,
            "the world has to be drawn for the take to be worth anything"
        );

        // ≙ `sub_54F3C0(0, entity)`: `flag = true`, таймер намеренно НЕ взводится заново.
        forms.set_camera_take(false);
        forms.pump(0.2, &mut screens);
        assert!(
            !forms.curtain_up(screens),
            "the timer was not re-armed, so the world stays visible inside the period"
        );

        forms.pump(0.1 + HM_PERIOD, &mut screens);
        assert!(
            forms.curtain_up(screens),
            "once the period is out the curtain comes back by itself"
        );
        assert!(!screens.gates().world_render);
    }

    #[test]
    fn entering_the_hidden_movement_form_raises_the_curtain_and_shows_state_eight() {
        let (mut forms, mut screens) = manager();
        assert_eq!(forms.current(), Form::None);
        assert!(!forms.curtain_up(screens));

        forms.enter_hm(SIDE_ENEMY, &mut screens);
        assert_eq!(forms.current(), Form::HiddenMovement);
        assert_eq!(screens.current(), GameScreenState::HiddenMovement);
        assert_eq!(screens.current_name(), Some("HiddenMovementScreen"));
        assert!(forms.curtain_up(screens));
        assert!(forms.clears_the_frame(screens));
        // Собственные ворота занавеса: `byte_70BC94` в 0, три звука затихают, а `sub_550550` в придачу отнимает камеру.
        assert!(!screens.gates().world_render);
        assert!(!screens.gates().sound_groups);
        assert!(!screens.gates().camera_input);
        // Вражеская сторона берёт ВЕРХНЮЮ половину.
        let state = forms
            .screen()
            .and_then(HiddenMovementScreen::backdrop_state);
        assert!(matches!(state, Some(3..=5)), "{state:?}");
    }

    #[test]
    fn the_side_code_chooses_the_half_and_an_unknown_one_changes_nothing() {
        let (mut forms, mut screens) = manager();
        forms.enter_hm(SIDE_CIVILIAN, &mut screens);
        let state = forms
            .screen()
            .and_then(HiddenMovementScreen::backdrop_state);
        assert!(matches!(state, Some(0..=2)), "{state:?}");

        // Сторона 4 — собственная игрока и не достигает ни одной ветки: фон остаётся.
        let before = forms
            .screen()
            .and_then(HiddenMovementScreen::backdrop_state);
        forms.enter_hm(4, &mut screens);
        assert_eq!(
            forms
                .screen()
                .and_then(HiddenMovementScreen::backdrop_state),
            before
        );
    }

    #[test]
    fn returning_the_turn_to_the_player_takes_the_curtain_down() {
        let (mut forms, mut screens) = manager();
        forms.enter_hm(SIDE_ENEMY, &mut screens);
        forms.enter_game(&mut screens);
        assert_eq!(forms.current(), Form::Game);
        assert_eq!(screens.current(), GameScreenState::None);
        assert!(!forms.curtain_up(screens));
        // `sub_550490` — единственная открывашка, что возвращает, и возвращает все три.
        assert_eq!(screens.gates(), crate::logic::screens::Gates::default());
    }

    #[test]
    fn the_bar_only_moves_while_the_hidden_movement_form_is_current() {
        let (mut forms, mut screens) = manager();
        // Собственная охрана `sub_5511D0`: нет формы, нет полосы.
        forms.set_progress(1.0);
        assert_eq!(forms.screen().expect("screen").bar_clip().2, 625);

        forms.enter_hm(SIDE_ENEMY, &mut screens);
        forms.set_progress(0.25);
        assert_eq!(
            forms.screen().expect("screen").bar_clip().2 - 172,
            (453.0f32 * 0.25) as i32
        );

        forms.enter_game(&mut screens);
        forms.set_progress(1.0);
        assert_eq!(
            forms.screen().expect("screen").bar_clip().2 - 172,
            (453.0f32 * 0.25) as i32,
            "the game form does not own the bar"
        );
    }

    #[test]
    fn the_form_re_asserts_the_curtain_every_three_seconds_and_not_oftener() {
        let (mut forms, mut screens) = manager();
        forms.enter_hm(SIDE_ENEMY, &mut screens);
        // `next_time` обнулён `on_enter`, первый pump срабатывает.
        forms.pump(0.0, &mut screens);
        assert!(forms.curtain_up(screens));
        // Враждебный тычок в экран между тиками НЕ отменяется до конца периода...
        forms.screen_mut().expect("screen").set_visible(false);
        forms.pump(2.9, &mut screens);
        assert!(!forms.curtain_up(screens));
        // ...и ОТМЕНЯЕТСЯ тиком на трёх секундах: в этом смысл таймера.
        forms.pump(3.0, &mut screens);
        assert!(forms.curtain_up(screens));

        // Форма игры вообще не прокачивается.
        forms.enter_game(&mut screens);
        forms.screen_mut().expect("screen").set_visible(false);
        forms.pump(100.0, &mut screens);
        assert!(!forms.screen().expect("screen").is_visible());
    }

    #[test]
    fn bar_only_keeps_the_curtain_up_but_stops_the_frame_being_cleared() {
        let (mut forms, mut screens) = manager();
        forms.enter_hm(SIDE_ENEMY, &mut screens);
        forms.set_bar_only(true);
        assert!(forms.curtain_up(screens));
        assert!(
            !forms.clears_the_frame(screens),
            "`hm 0` skips the Clear as well as the backdrop"
        );
    }

    #[test]
    fn a_manager_with_no_sheet_at_all_never_claims_a_curtain() {
        let mut forms = FormMgr::new(None);
        let mut screens = Screens::new();
        forms.enter_hm(SIDE_ENEMY, &mut screens);
        assert_eq!(screens.current(), GameScreenState::HiddenMovement);
        assert!(
            !forms.curtain_up(screens),
            "nothing to draw, nothing to clear"
        );
        assert!(!forms.clears_the_frame(screens));
    }
}
