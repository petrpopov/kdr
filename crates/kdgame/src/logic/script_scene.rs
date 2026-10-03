//! `sscene(...)` как РЕЖИМ: две чёрные шторы, принудительный `game.anispeed`, HUD, скрытый по
//! имени, и счётчик вложенности, делающий вложенные сцены одним режимом.
//! Форма — разведка (§Q7); всё с `[ДИЗ]` прочитано из `kdgame.exe`, потому что §Q7 — `[ПСК]`, и три
//! его утверждения оказались неверны (см. «Три поправки»).
//!
//! # Оригинал по функциям
//!
//! | VA | что | здесь |
//! |---|---|---|
//! | `0x634B80` | `SceneLock::SceneLock` — `dword_711688++`, входит только `0 -> 1` | [`ScriptSceneMode::acquire`] |
//! | `0x634BB0` | `SceneLock::~SceneLock` — `--dword_711688`, выходит только `1 -> 0` | [`ScriptSceneMode::release`] |
//! | `0x634BD0` | вход в режим | [`ScriptSceneMode::enter`] |
//! | `0x6350B0` | выход | [`ScriptSceneMode::leave`] |
//! | `0x4748A0` | `ScriptSceneScreen::ScriptSceneScreen` — полный экран, два ребёнка `Curtain` | [`ScriptSceneScreen::new`] |
//! | `0x474E50` | `Curtain::place(which)` — планка в 15%, верх или низ | [`ScriptSceneScreen::layout`] |
//! | `0x474BF0` | заливка шторы: `Blt(DDBLT_COLORFILL, dwFillColor = 0)` | [`CURTAIN_COLOR`] |
//! | `0x6341B0` | ворота: можно ли уже начинать сцену | [`ScriptSceneMode::gate_open`] |
//!
//! # Три поправки к §Q7 по дизассемблеру
//!
//! §Q7 писали по Hex-Rays: три из четырёх дескрипторов виджетов названы общими «менеджерами». Это
//! не так: каждый `off_*` — указатель на ИМЯ, имена прочитаны из образа (`.rdata`, `0x685774` /
//! `0x685050` / `0x687394` / `0x687384`):
//! 1. **`sub_481B90()` — виджет `GameScreen`** (`off_6F20F4 -> "GameScreen"`), а не «корневой
//!    менеджер». Цикл прячет и строки HUD, и дочерние экраны, между которыми переключает
//!    `sub_4816D0` — один список, как у оригинала.
//! 2. **Единственный ребёнок, которого сцена НЕ прячет, — `DialogScreen`** (`off_6F1F84 ->
//!    "DialogScreen"`): туда `PoL::SayAct` кладёт реплику (§Q8), так что сцена может говорить.
//! 3. ⛔ **`sub_482490()` — `HiddenMovementScreen`** (`off_6F27E4`), а не «второй менеджер», и его
//!    скрытие НЕ блокирует ввод игрока. Утверждение §Q7 `[ВЫВ]` «ввод игрока заблокирован» снято:
//!    ни одна из двух функций ввода не трогает. Пара запоминает, был ли поднят занавес скрытого
//!    движения, и возвращает его на выходе — потому выход считает два флага звук/мир из
//!    сохранённого бита (`0x6351C5`: `cmp byte [ebx+9], 0; sete al; push eax; call sub_522560`).
//! Четвёртое, помельче: §Q7 «глушит звуковые группы 3, 5, 2» при входе. Наоборот: `[ДИЗ]`
//! `0x635080`/`0x635087` — `push 1; call sub_522560` и `push 1; call sub_522520`, а `sub_522520(1)`
//! — аргумент ОБЫЧНОЙ игры ([`crate::logic::screens::Screens::set_sound_groups`]). Катсцена
//! показывает мир и слышна; три группы глушит только занавес скрытого движения.
//!
//! # Ворота — экран ЗАГРУЗКИ и больше ничего
//!
//! `sub_6341B0` ищет `off_6F27E0` в менеджере виджетов и разрешает сцену, если его нет или он
//! невидим; `off_6F27E0` указывает на `"LoadingScreen"` (`0x687384`). Значит, «сцена ждёт, пока
//! свободен экран» — конкретно: объявленная на `on start` сцена не начинается, пока грузится
//! уровень.
//!
//! # Чего здесь нет
//!
//! * **Пропуска катсцены нет.** `ScriptSceneScreen` переопределяет 2 из 43 слотов `Dialog`
//!   (деструктор и слот 13) и обработчика клавиш не имеет; у `ScriptSceneAct` нет входа «прервать».
//!   Вывод §Q7 стоит, порт его не добавляет.
//! * **`sub_47B860(0)`/`(1)`** — ctor/dtor `ScriptSceneScreen` переключают тот же флаг, что
//!   `Screens::show` для `HiddenMovement`/`Panic` против `None`. Что он запирает, не установлено,
//!   поэтому здесь не пишется.
//! * **`sub_547740(2)` / `sub_5464C0(2)`** — пара ставит и снимает бит 2 `dword_7049F8` и метит
//!   каждый объект уровня `|= 0x40`; такой учёт перерисовки у порта отсутствует.

use super::interface::{Region, Screen, BASE_HEIGHT, BASE_WIDTH};
use super::screens::{set_visible, GameScreenState, Screens};
use crate::level::ui::{Rect, UiBuilder};

/// `[ДИЗ]` `0x68775C` = `9A 99 19 3E` = `0.15f`: множитель, который `sub_474E50` применяет к высоте
/// РОДИТЕЛЯ (`mulss xmm0, dword ptr [0x68775c]` на `0x474F0B` после `cvtdq2ps` от `y2 - y1`).
pub const CURTAIN_FRACTION: f32 = 0.15;

/// `[ДИЗ]` два имени детей конструктора — строки на `0x687750` и `0x687754`, в
/// `Widget::Widget(name)` (`sub_4BA200`) на `0x474916` / `0x47495B`.
pub const CURTAIN_TOP: &str = "top";
/// См. [`CURTAIN_TOP`].
pub const CURTAIN_BOTTOM: &str = "bottom";

/// `[ДИЗ]` `sub_474BF0` (`0x474BF0`) заливает всю поверхность шторы
/// `IDirectDrawSurface7::Blt(nullptr, nullptr, nullptr, 0x400 /* DDBLT_COLORFILL */, &fx)` с
/// `fx.dwSize = 0x64` и `fx.dwFillColor` (смещение 80, `0x474C5A`) = **0**: непрозрачный чёрный без
/// картинки — поэтому для экрана нет ни `.tga`, ни `Scripts/interface/ScriptSceneScreen.txt`.
pub const CURTAIN_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// `[ДИЗ]` `0x634CFC` / `0x634D06`: `mov dword ptr [0x70c378], 0x40000000` и то же в `0x6F1EAC`:
/// `0x40000000` = `2.0f`.
/// Обе ячейки — `game.anispeed` (`crate::level::scene::GameScene::anispeed`): катсцена идёт на 2.0
/// при любом ползунке, `0x6350B0` возвращает значение игрока.
pub const SCENE_ANISPEED: f32 = 2.0;

/// `[ДИЗ]` `off_6F1F84 -> 0x685050 -> "DialogScreen"`: единственный ребёнок `GameScreen`, который
/// цикл входа переступает (`call sub_481960; cmp esi, eax; je` на `0x634DF0..0x634DF7`);
/// `PoL::SayAct` пишет в него реплику.
pub const KEPT_SCREEN: &str = "DialogScreen";

/// `[ДИЗ]` `off_6F27E4 -> 0x687394 -> "HiddenMovementScreen"`: ребёнок, чью видимость вход
/// сохраняет в `this+9`, а выход превращает во флаги мира/звука.
pub const CURTAIN_SCREEN: &str = "HiddenMovementScreen";

/// `[ДИЗ]` `off_6F27E0 -> 0x687384 -> "LoadingScreen"`: ворота, о которых спрашивает `sub_6341B0`.
pub const GATE_SCREEN: &str = "LoadingScreen";

/// ≙ `ScriptSceneScreen` (vtable `0x6875E4`) как его оставляет `sub_4748A0` (`0x4748A0`): диалог
/// размером с устройство, два ребёнка `Curtain` и ничего больше.
/// `[ДИЗ]` Менеджер виджетов знает экран по имени `off_6F27EC -> 0x6873BC -> `"ScriptSceneScreen"`:
/// `sub_465E40` ищет имя перед постройкой и добавляет результат на **слой 5** (`push 5` на
/// `0x465E9C`), `sub_464790` убирает то же имя на выходе. Здесь это не константы: порт держит экран
/// в поле, а не в списке детей ([`ScriptSceneMode::screen`]).
/// Конструктор, `0x4748A0..0x4749C2`:
///
/// ```text
/// sub_4BA8C0(0, 0, sub_493130(), sub_493140())   ; the screen's own box = the whole device
/// this[0x54] = new Curtain("top");     sub_45CDC0(this, top, 1)     ; child at layer 1
/// this[0x58] = new Curtain("bottom");  sub_45CDC0(this, bottom, 2)  ; child at layer 2
/// ecx = this[0x54]; sub_474E50(0)      ; place the top bar
/// ecx = this[0x58]; sub_474E50(1)      ; place the bottom bar
/// sub_47B860(0); this->SetVisible(1)
/// ```
///
/// ⚠️ **Анимации выезда НЕТ**, вопреки «анимации выезда» §Q7: у `sub_474E50` нет таймера,
/// интерполяции и покадрового вызывающего — он заливает поверхность планки (`sub_474BF0`) и один
/// раз ставит прямоугольник. Планки появляются сразу в полную высоту.
/// ⚠️ **Шов порта.** Оригинал читает размер устройства один раз, в конструкторе: видеорежим при
/// уровне не меняется. Окно порта можно растянуть, поэтому ту же формулу повторяет [`Self::layout`]
/// — как пере-якорится каждый экран порта каждый кадр ([`crate::logic::screens::apply_anchors`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptSceneScreen {
    /// Собственный ящик экрана `(0, 0, device_width, device_height)`.
    sheet: Region,
    /// `this+0x54`, штора `"top"`.
    top: Region,
    /// `this+0x58`, штора `"bottom"`.
    bottom: Region,
    /// Байт `+20`, который пишет `Widget::SetVisible` (слот 17); конструктор заканчивает его установкой.
    visible: bool,
}

impl ScriptSceneScreen {
    /// ≙ `sub_4748A0` для устройства `width` x `height`.
    #[must_use]
    pub fn new(width: i32, height: i32) -> ScriptSceneScreen {
        let mut screen = ScriptSceneScreen {
            sheet: Region::rect(0, 0, width, height),
            top: Region::default(),
            bottom: Region::default(),
            visible: true,
        };
        screen.layout(width, height);
        screen
    }

    /// ≙ два вызова `sub_474E50` (`0x474E50`), арифметика дизассемблирована на `0x474EE7..0x474FD8`:
    ///
    /// ```text
    /// edi   = parent.x2 - parent.x1                       ; 0x474EE7
    /// ecx   = parent.y2 - parent.y1                       ; 0x474EFE
    /// bar   = (int)((float)ecx * [0x68775c] /* 0.15f */)  ; 0x474F0B, cvttss2si
    /// which == 0:  setRect(0, 0,        edi, bar)         ; 0x474FC7
    /// which == 1:  setRect(0, ecx - bar, edi, ecx)        ; 0x474FBD
    /// ```
    ///
    /// Усечение — `cvttss2si`, к нулю: `as i32` над `f32` в Rust.
    pub fn layout(&mut self, width: i32, height: i32) {
        self.sheet = Region::rect(0, 0, width, height);
        let bar = (height as f32 * CURTAIN_FRACTION) as i32;
        self.top = Region::rect(0, 0, width, bar);
        self.bottom = Region::rect(0, height - bar, width, height);
    }

    /// Ящик шторы `(left, top, right, bottom)` по имени [`CURTAIN_TOP`] или [`CURTAIN_BOTTOM`] —
    /// оригинал адресует их по имени, как и тест.
    #[must_use]
    pub fn curtain(&self, name: &str) -> Option<(i32, i32, i32, i32)> {
        match name {
            CURTAIN_TOP => Some(self.top.bounds()),
            CURTAIN_BOTTOM => Some(self.bottom.bounds()),
            _ => None,
        }
    }

    /// Собственный ящик экрана.
    #[must_use]
    pub fn sheet(&self) -> (i32, i32, i32, i32) {
        self.sheet.bounds()
    }

    /// ≙ slot 17 (`sub_4BB5B0`).
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// ≙ slot 18 (`sub_62B300`).
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// ≙ `Dialog::render` (слот 15, `sub_4BB4A0`) над двумя детьми: каждая `Curtain` — обычный
    /// `Widget`, поверхность которого `sub_474BF0` залил нулём, так что в кадр попадают два
    /// непрозрачных чёрных прямоугольника и больше ничего.
    pub fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        if !self.visible {
            return;
        }
        for region in [&self.top, &self.bottom] {
            let (left, top, right, bottom) = region.bounds();
            builder.fill(CURTAIN_COLOR, [left, top, right, bottom], clip);
        }
    }
}

/// Что нужно [`ScriptSceneMode`] при входе и выходе: лист `GameScreen`, строки которого он прячет,
/// и машина дочерних экранов.
/// Связка, а не четыре аргумента: оба входа берут один набор, а `GameScene` отдаёт три
/// непересекающихся заимствования полей в одном выражении.
pub struct SceneStage<'a> {
    /// ≙ `sub_481B90()` — виджет `GameScreen`, то есть лист HUD порта.
    /// `None` на уровне без интерфейса (так в большинстве тестов).
    pub hud: Option<&'a mut Screen>,
    /// ≙ дочерние экраны, между которыми переключает `sub_4816D0` (`Screens::show`); порт держит
    /// ОДИН текущий, а у оригинала список детей, поэтому «спрятать всех, кроме `DialogScreen`»
    /// становится «опустить текущий, если он не `DialogScreen`».
    pub screens: &'a mut Screens,
    /// Устройство для [`ScriptSceneScreen::layout`].
    pub width: i32,
    pub height: i32,
}

/// Два сохранённых бита виджета в порядке `sub_634BD0`: имя в вектор строк `this+3`, `isEnabled()`
/// в битовый вектор `this+6`, `isVisible()` в `this+11`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SavedWidget {
    name: String,
    enabled: bool,
    visible: bool,
}

/// Всё, что `sub_634BD0` сохраняет, чтобы `sub_6350B0` вернул, — нагрузка RAII-замка.
#[derive(Debug, Clone, PartialEq)]
struct SavedStage {
    /// `this+0` / `this+1`: две ячейки `game.anispeed`.
    anispeed: f32,
    /// `this+8`: `GameScreen.isVisible()`.
    game_screen_visible: bool,
    /// `this+10`: `GameScreen.isEnabled()`.
    game_screen_enabled: bool,
    /// `this+9`: `HiddenMovementScreen.isVisible()`.
    /// Выход превращает ЭТО во флаги мира и звука — только ради этого оно и сохраняется.
    curtain_screen_visible: bool,
    /// Замена порта для «какой дочерний экран был поднят» ([`SceneStage::screens`]).
    screen_state: GameScreenState,
    /// `this+3..this+4`: имена в порядке детей всего, что вход спрятал.
    widgets: Vec<SavedWidget>,
}

/// ≙ счётчик `dword_711688` и состояние, которое его переход `0 -> 1` забирает, а `1 -> 0` возвращает.
/// **Счётчик — причина, по которой вложенная `sscene` режим не ломает.** `sub_634B80` увеличивает и
/// входит только на `0 -> 1`; `sub_634BB0` уменьшает и выходит только на `1 -> 0`. Сцена в сцене
/// поднимает шторы один раз и опускает один раз; внутренняя не возвращает HUD из-под внешней.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScriptSceneMode {
    /// `dword_711688`.
    depth: u32,
    saved: Option<SavedStage>,
    screen: Option<ScriptSceneScreen>,
    /// Размер устройства, под который шторы разложены в последний раз.
    /// Засеян авторской базой `Dialog::Dialog` (`0x45C9AD`: `0x280` x `0x1E0`), чтобы режим,
    /// вошедший до первого кадра, имел шторы верной пропорции.
    size: (i32, i32),
}

impl ScriptSceneMode {
    /// Режим, в который никто не входил.
    #[must_use]
    pub fn new() -> ScriptSceneMode {
        ScriptSceneMode {
            depth: 0,
            saved: None,
            screen: None,
            size: (BASE_WIDTH, BASE_HEIGHT),
        }
    }

    /// `dword_711688` — сколько замков `sscene` живы.
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.depth
    }

    /// Идёт ли катсцена?
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.depth > 0
    }

    /// Шторы, пока они есть.
    #[must_use]
    pub fn screen(&self) -> Option<&ScriptSceneScreen> {
        self.screen.as_ref()
    }

    /// ≙ `sub_6341B0` (`0x6341B0`): можно ли начать сцену сейчас?
    /// Оригинал спрашивает у менеджера виджетов ребёнка `"LoadingScreen"` и разрешает, когда его
    /// нет или он невидим. У порта экран загрузки — отдельная сцена `skin_ui`
    /// (`crate::shell::loading_screen`), и сцена уровня не тикает, пока он не ушёл: ворота открыты
    /// структурно. Аргумент оставлен, чтобы будущему оверлею загрузки было где ответить.
    #[must_use]
    pub fn gate_open(screens: Screens) -> bool {
        screens.current_name() != Some(GATE_SCREEN)
    }

    /// ≙ `SceneLock::SceneLock` (`sub_634B80`, `0x634B80`): `dword_711688++`, вход — только на
    /// переходе `0 -> 1`.
    /// Возвращает `game.anispeed`, который вызывающий должен теперь поставить:
    /// `Some(`[`SCENE_ANISPEED`]`)` на переходе, иначе `None`. Значение уходит наружу, потому что
    /// живая смена `anispeed` перемасштабирует измеренные скорости корневого движения тел, а это
    /// умеет только `GameScene`.
    pub fn acquire(&mut self, stage: SceneStage<'_>, anispeed: f32) -> Option<f32> {
        let first = self.depth == 0;
        self.depth += 1;
        if !first {
            return None;
        }
        self.enter(stage, anispeed);
        Some(SCENE_ANISPEED)
    }

    /// ≙ `SceneLock::~SceneLock` (`sub_634BB0`, `0x634BB0`): `--dword_711688`, выход только на
    /// переходе `1 -> 0`.
    /// Возвращает `game.anispeed`, который вернуть.
    pub fn release(&mut self, stage: SceneStage<'_>) -> Option<f32> {
        if self.depth == 0 {
            return None;
        }
        self.depth -= 1;
        if self.depth != 0 {
            return None;
        }
        self.leave(stage)
    }

    /// ≙ `sub_634BD0` (`0x634BD0`) в его порядке.
    fn enter(&mut self, stage: SceneStage<'_>, anispeed: f32) {
        let SceneStage {
            hud,
            screens,
            width,
            height,
        } = stage;
        let screen_state = screens.current();
        let mut saved = SavedStage {
            // `*this = dword_70C378; *(this + 1) = dword_6F1EAC` — у порта одно значение:
            // `GameScene::anispeed` — единая ячейка обоих глобалов движка.
            anispeed,
            // `*((_BYTE *)v1 + 8) = GameScreen.isVisible()`, `+10 = GameScreen.isEnabled()`. У
            // листа HUD порта своего байта видимости нет (рисуется, пока не поднят дочерний экран),
            // поэтому оба `true`, как в игре.
            game_screen_visible: true,
            game_screen_enabled: true,
            // `*((_BYTE *)v1 + 9) = HiddenMovementScreen.isVisible()`. Спрашивается ПО ИМЕНИ, как у
            // `sub_482490`: у оригинала нет enum, есть дескриптор.
            curtain_screen_visible: screen_state.screen_name() == Some(CURTAIN_SCREEN),
            screen_state,
            widgets: Vec::new(),
        };
        // Обход детей, `0x634DF0..0x634F56`: каждый ребёнок `GameScreen` кроме `DialogScreen`
        // сохраняет имя и два бита и отключается — `vt[100](child, 0)` = SetEnabled, `vt[68](child,
        // 0)` = SetVisible.
        if let Some(sheet) = hud {
            for widget in &mut sheet.widgets {
                if widget.name == KEPT_SCREEN {
                    continue;
                }
                saved.widgets.push(SavedWidget {
                    name: widget.name.clone(),
                    enabled: widget.enabled,
                    visible: widget.visible,
                });
                widget.enabled = false;
                set_visible(widget, false);
            }
        }
        // `sub_482490()->SetVisible(0)` — занавес скрытого движения уходит на время сцены; у порта
        // это то же действие, что опустить текущий дочерний экран. `DialogScreen` щадится по той же
        // причине, что в цикле выше.
        if screen_state.screen_name() != Some(KEPT_SCREEN) {
            screens.show(GameScreenState::None);
        }
        // `sub_465E40(GameScreen)`: построить `ScriptSceneScreen` и добавить на слой 5.
        self.size = (width, height);
        self.screen = Some(ScriptSceneScreen::new(width, height));
        // `[ДИЗ]` `0x635080`/`0x635087`: `push 1; call sub_522560` и `push 1; call sub_522520`: мир
        // рисуется и три звуковые группы слышны (модульный док).
        screens.set_world_render(true);
        screens.set_sound_groups(true);
        self.saved = Some(saved);
    }

    /// ≙ `sub_6350B0` (`0x6350B0`) в его порядке. Возвращает `game.anispeed` для восстановления.
    fn leave(&mut self, stage: SceneStage<'_>) -> Option<f32> {
        let SceneStage {
            hud,
            screens,
            width,
            height,
        } = stage;
        self.size = (width, height);
        let saved = self.saved.take()?;
        // `sub_464790(GameScreen)` — экран убирается по ИМЕНИ (`off_6F27EC`).
        self.screen = None;
        // `sub_522560(saved_hm_visible == 0)`, `sub_522520(...)` на `0x6351C5`/`0x6351D5`: оба
        // флага из СОХРАНЁННОГО бита, поэтому сцена, начавшаяся при поднятом занавесе скрытого
        // движения, оставляет мир тёмным, а не рвёт занавес.
        let lit = !saved.curtain_screen_visible;
        screens.set_world_render(lit);
        screens.set_sound_groups(lit);
        // ...и сам экран поднимается обратно — у порта это поле машины состояний.
        screens.show(saved.screen_state);
        // Цикл восстановления, `0x635233..0x635376`: по каждому СОХРАНЁННОМУ имени виджет ищется
        // заново (`GameScreen->vt[16](name)`) и оба бита возвращаются. Пропавшее имя пропускается
        // (`if ( v20 != 0 )`), а уже скрытый до сцены виджет получает свой `false` — ради этого бит
        // и сохраняется, а не предполагается.
        if let Some(sheet) = hud {
            for entry in &saved.widgets {
                let Some(widget) = sheet.widget_mut(&entry.name) else {
                    continue;
                };
                widget.enabled = entry.enabled;
                set_visible(widget, entry.visible);
            }
        }
        // `0x63537C..0x63538D`: `movss [0x70c378], xmm0` / `movss [0x6f1eac], xmm0` — самое
        // последнее, что делает выход.
        Some(saved.anispeed)
    }

    /// Повторить [`ScriptSceneScreen::layout`] для текущего размера устройства (шов порта, описан у
    /// того метода).
    /// Дёшево и идемпотентно, кадр может звать безусловно.
    pub fn layout(&mut self, width: i32, height: i32) {
        self.size = (width, height);
        if let Some(screen) = self.screen.as_mut() {
            screen.layout(width, height);
        }
    }

    /// Две чёрные планки, если сцена идёт.
    pub fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        if let Some(screen) = self.screen.as_ref() {
            screen.draw(builder, clip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::ui::{UiBuilder, UiResources};
    use crate::logic::interface::Screen;

    /// Лист HUD в миниатюре: три обычные строки и один ребёнок, который сцена обязана пощадить.
    const SHEET: &str = "name\ttype\tregion\r\n\
\t\t0,0,640,480\r\n\
metal\twidget\t0,400,360,480\r\n\
run\twidget\t10,410,40,440\r\n\
DialogScreen\twidget\t0,0,640,200\r\n";

    fn hud() -> Screen {
        Screen::parse("GameScreen.txt", SHEET.as_bytes()).expect("parse")
    }

    fn stage<'a>(hud: &'a mut Screen, screens: &'a mut Screens) -> SceneStage<'a> {
        SceneStage {
            hud: Some(hud),
            screens,
            width: 800,
            height: 600,
        }
    }

    #[test]
    fn the_curtains_are_fifteen_percent_of_the_screen_top_and_bottom() {
        let screen = ScriptSceneScreen::new(800, 600);
        // `(int)(600 * 0.15f)` = 90.
        assert_eq!(screen.curtain(CURTAIN_TOP), Some((0, 0, 800, 90)));
        assert_eq!(screen.curtain(CURTAIN_BOTTOM), Some((0, 510, 800, 600)));
        assert_eq!(screen.sheet(), (0, 0, 800, 600));
        assert!(screen.is_visible());
        assert_eq!(screen.curtain("middle"), None);

        // Усечение — `cvttss2si`, к нулю: `480 * 0.15 = 72` точно, `481 * 0.15 = 72.15`.
        for (height, bar) in [(480, 72), (481, 72), (487, 73), (1080, 162), (7, 1), (5, 0)] {
            let screen = ScriptSceneScreen::new(1024, height);
            assert_eq!(
                screen.curtain(CURTAIN_TOP),
                Some((0, 0, 1024, bar)),
                "height {height}"
            );
            assert_eq!(
                screen.curtain(CURTAIN_BOTTOM),
                Some((0, height - bar, 1024, height)),
                "height {height}"
            );
        }
    }

    #[test]
    fn the_curtains_draw_two_opaque_black_bars_and_nothing_else() {
        let screen = ScriptSceneScreen::new(800, 600);
        let resources = UiResources::new();
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 800, 600]);
        let frame = builder.finish();
        assert_eq!(frame.counts(), (2, 0));
        assert_eq!(frame.quads[0].dst, [0, 0, 800, 90]);
        assert_eq!(frame.quads[1].dst, [0, 510, 800, 600]);
        for quad in &frame.quads {
            assert_eq!(quad.color, CURTAIN_COLOR);
        }
        // Одна общая текстура: у заливки картинки нет.
        assert_eq!(frame.textures.len(), 1);

        // ...а невидимый экран не рисует ничего, как слот 15 возвращается по байту `+20`.
        let mut screen = screen;
        screen.set_visible(false);
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 800, 600]);
        assert!(builder.finish().is_empty());
    }

    #[test]
    fn entering_the_mode_hides_every_hud_row_but_the_dialog_screen() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();
        assert!(!mode.is_active());
        // Берётся ДО, а не предполагается: строка `widget` рождается отключённой (`0x48C27B`), и
        // тест, ждущий `true`, мерил бы собственную догадку, а не восстановление.
        let before: Vec<(bool, bool)> = ["metal", "run", KEPT_SCREEN]
            .into_iter()
            .map(|name| {
                let widget = sheet.widget(name).expect(name);
                (widget.visible, widget.enabled)
            })
            .collect();

        let anispeed = mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        assert_eq!(
            anispeed,
            Some(2.0),
            "the scene forces `game.anispeed` to 2.0"
        );
        assert_eq!(mode.depth(), 1);
        assert!(mode.is_active());
        for name in ["metal", "run"] {
            let widget = sheet.widget(name).expect(name);
            assert!(!widget.visible, "{name} must be hidden");
            assert!(!widget.enabled, "{name} must be switched off");
        }
        let kept = sheet.widget(KEPT_SCREEN).expect("the dialog row");
        assert!(
            kept.visible,
            "`DialogScreen` is the one child the scene spares"
        );
        // Шторы подняты, в размере, который передала сцена.
        let screen = mode.screen().expect("the curtains");
        assert_eq!(screen.curtain(CURTAIN_TOP), Some((0, 0, 800, 90)));

        let back = mode.release(stage(&mut sheet, &mut screens));
        assert_eq!(back, Some(1.5), "the player's own anispeed comes back");
        assert_eq!(mode.depth(), 0);
        assert!(mode.screen().is_none(), "the screen is removed by name");
        let after: Vec<(bool, bool)> = ["metal", "run", KEPT_SCREEN]
            .into_iter()
            .map(|name| {
                let widget = sheet.widget(name).expect(name);
                (widget.visible, widget.enabled)
            })
            .collect();
        assert_eq!(after, before, "every row is back exactly as it was found");
    }

    /// Восстановление ПО ИМЕНИ и ПО ЗНАЧЕНИЮ: строка, уже скрытая игрой по своим причинам, остаётся скрытой.
    /// Восстановление «всё включить» зажигало бы пол-HUD при первой же сцене во время хода
    /// компьютера.
    #[test]
    fn a_row_that_was_already_hidden_is_still_hidden_afterwards() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        sheet.widget_mut("run").expect("run").visible = false;
        sheet.widget_mut("run").expect("run").enabled = false;
        let mut mode = ScriptSceneMode::new();

        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        mode.release(stage(&mut sheet, &mut screens));

        let run = sheet.widget("run").expect("run");
        assert!(
            !run.visible,
            "it was hidden before the scene and stays hidden"
        );
        assert!(!run.enabled);
        let metal = sheet.widget("metal").expect("metal");
        assert!(
            metal.visible,
            "...and its neighbour, which was up, is up again"
        );
    }

    /// `dword_711688`: вложенные сцены — ОДИН режим; внутренний замок не возвращает HUD.
    #[test]
    fn nested_scenes_enter_once_and_leave_once() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();

        assert_eq!(
            mode.acquire(stage(&mut sheet, &mut screens), 1.5),
            Some(2.0)
        );
        assert_eq!(
            mode.acquire(stage(&mut sheet, &mut screens), 2.0),
            None,
            "the inner lock enters nothing"
        );
        assert_eq!(mode.depth(), 2);
        assert!(!sheet.widget("run").expect("run").visible);

        assert_eq!(
            mode.release(stage(&mut sheet, &mut screens)),
            None,
            "the inner lock leaves nothing"
        );
        assert_eq!(mode.depth(), 1);
        assert!(
            !sheet.widget("run").expect("run").visible,
            "the HUD is still down while the outer scene runs"
        );
        assert!(mode.screen().is_some(), "and the curtains are still up");

        assert_eq!(mode.release(stage(&mut sheet, &mut screens)), Some(1.5));
        assert_eq!(mode.depth(), 0);
        assert!(sheet.widget("run").expect("run").visible);
        assert!(mode.screen().is_none());

        // Выход без замков — не операция, а не переполнение вниз.
        assert_eq!(mode.release(stage(&mut sheet, &mut screens)), None);
        assert_eq!(mode.depth(), 0);
    }

    /// Два флага, которые выход считает из СОХРАНЁННОГО бита скрытого движения (`0x6351C5`).
    #[test]
    fn the_world_and_the_sound_come_back_the_way_they_were_found() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();

        // Обычная игра: экран занавеса опущен, сцена оставляет всё освещённым.
        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        assert!(screens.gates().world_render);
        assert!(screens.gates().sound_groups);
        mode.release(stage(&mut sheet, &mut screens));
        assert!(screens.gates().world_render);
        assert!(screens.gates().sound_groups);
        assert_eq!(screens.current(), GameScreenState::None);

        // Сцена под занавесом скрытого движения: сама сцена показывает мир и слышна, выход
        // возвращает темноту.
        screens.open(GameScreenState::HiddenMovement);
        assert!(!screens.gates().world_render);
        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        assert!(
            screens.gates().world_render,
            "a cutscene is never blacked out"
        );
        assert!(screens.gates().sound_groups);
        assert_eq!(screens.current(), GameScreenState::None);
        mode.release(stage(&mut sheet, &mut screens));
        assert!(!screens.gates().world_render);
        assert!(!screens.gates().sound_groups);
        assert_eq!(screens.current(), GameScreenState::HiddenMovement);
    }

    /// `DialogScreen` щадится и машиной экранов, и циклом виджетов: говорящая сцена не должна
    /// опускать то, во что говорит.
    #[test]
    fn a_dialog_that_is_already_up_survives_the_scene() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();
        screens.open(GameScreenState::Dialog);

        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        assert_eq!(screens.current(), GameScreenState::Dialog);
        mode.release(stage(&mut sheet, &mut screens));
        assert_eq!(screens.current(), GameScreenState::Dialog);
    }

    #[test]
    fn the_gate_is_the_loading_screen_and_nothing_else() {
        let mut screens = Screens::new();
        assert!(ScriptSceneMode::gate_open(screens));
        // Каждый экран, который моделирует порт, — другой, и ни один не закрывает ворота.
        for state in GameScreenState::ALL {
            screens.show(state);
            assert!(
                ScriptSceneMode::gate_open(screens),
                "{state:?} is not `LoadingScreen`"
            );
        }
    }

    #[test]
    fn a_resize_moves_the_curtains_with_the_window() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();
        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        mode.layout(1920, 1080);
        assert_eq!(
            mode.screen().expect("curtains").curtain(CURTAIN_BOTTOM),
            Some((0, 918, 1920, 1080))
        );
        // ...а режиму, в который никто не входил, раскладывать нечего.
        let mut idle = ScriptSceneMode::new();
        idle.layout(1920, 1080);
        assert!(idle.screen().is_none());
    }

    #[test]
    fn a_level_with_no_interface_still_enters_and_leaves_the_mode() {
        let mut screens = Screens::new();
        let mut mode = ScriptSceneMode::new();
        let stage = SceneStage {
            hud: None,
            screens: &mut screens,
            width: 640,
            height: 480,
        };
        assert_eq!(mode.acquire(stage, 1.5), Some(2.0));
        assert!(mode.screen().is_some());
        let stage = SceneStage {
            hud: None,
            screens: &mut screens,
            width: 640,
            height: 480,
        };
        assert_eq!(mode.release(stage), Some(1.5));
        assert!(mode.screen().is_none());
    }
}
