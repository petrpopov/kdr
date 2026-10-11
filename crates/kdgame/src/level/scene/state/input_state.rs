use crate::level::scene::*;

/// Ввод: нажатые клавиши и кнопки мыши, смещение курсора, захват, двойной щелчок, размер кадра и масштаб интерфейса.
pub(in crate::level::scene) struct InputState {
    /// Раскладка клавиш из `kdrport_config/keys.cfg` (умолчания — клавиши оригинала и добавки порта); читается при сборке сцены.
    pub(in crate::level::scene) keymap: SceneKeymap,
    pub(in crate::level::scene) pressed: PressedKeys,
    pub(in crate::level::scene) captured: bool,
    /// Детектор пары кликов ≙ `CMouse` оригинала ([`crate::level::double_click`]).
    /// Обновляется на каждое нажатие левой кнопки до разбора: пара живёт на МЫШИ, а не на виджете.
    pub(in crate::level::scene) double_click: crate::level::double_click::DoubleClick,
    /// Физический размер кадра по последнему [`GameScene::render`]; нужен [`GameScene::update_cursor_pick`], который бывает из цикла событий.
    /// `(0, 0)` до первого кадра = «целиться не во что».
    pub(in crate::level::scene) frame_size: (u32, u32),
    /// HiDPI: ЦЕЛЫЙ масштаб интерфейсного слоя ([`skin_ui::scene::GpuFrame::whole_ui_scale`]).
    /// Раскладка и хит-тест интерфейса идут в логических пикселях «[`Self::frame_size`] ÷ [`Self::ui_scale`]» ([`GameScene::ui_canvas`]),
    /// иначе HUD 640×480 на retina был бы мелким. Физическим остаётся кадр; пишется из [`GameScene::render`] и [`UiEvent::ScaleFactorChanged`]. `1` до первого кадра.
    pub(in crate::level::scene) ui_scale: u32,
    /// Собственный курсор порта ≙ `CMouse+0x10`/`+0x14` (снимок `dword_70DA40`/`dword_70DA44`),
    /// физические пиксели кадра; не позиция ОС-указателя: двигают относительные счётчики
    /// (`UiEvent::RelativeMouseMotion` → [`GameScene::advance_own_cursor`], ≙ {ДИЗ} `0x4AD1F3`), зажим
    /// `[-1, W] × [-1, H]` ({ДИЗ} `0x46AE56`: `sub_4AD600(-1, -1, width, height)`), арифметика —
    /// [`crate::logic::cursor`]. Нужен полосе краевого скролла (`x < 2.0`, `x > W - 3`, {ДИЗ}
    /// `0x682300`, `0x403094`): с позицией ОС события за кромкой пропадали. `None` до первого
    /// кадра, затем [`GameScene::own_cursor`] сеет центром (`sub_46AE20` → `sub_4AD640(width >> 1,
    /// height >> 1)`, {ДИЗ} `0x46AE61`).
    pub(in crate::level::scene) cursor_screen: Option<(f32, f32)>,
    /// Зажатые кнопки мыши `(left, right, middle)` для жестов камеры (`sub_402CF0`).
    /// ПСК: какая глобальная оригинала (`dword_70DA68`, `dword_70DA5C`, `dword_70DA74`) какая кнопка — не определено.
    /// ОТСТУПЛЕНИЕ: орбита — правая кнопка, зум — левая+правая, сдвиг сцены — средняя (левая занята тактическим кликом).
    pub(in crate::level::scene) mouse: MouseButtons,
    /// Сдвиг мыши с прошлого тика, уже умноженный на [`Self::mouse_sensitivity`] (`dword_70DA48`/`dword_70DA4C`).
    /// Копится из `UiEvent::RelativeMouseMotion`, а НЕ из разности `CursorPosition`: оригинал читает относительные счётчики
    /// DirectInput (`CMouse::poll`, {ДИЗ} `0x4AD1AA`), а позиция ОС уже прошла кривую ускорения. `CursorPosition` ведёт только выбор и краевой скролл.
    pub(in crate::level::scene) cursor_delta: (f32, f32),
    /// `system.input.sensitivity` — `CMouse+0xC`, множитель внутри устройства ({ДИЗ} `0x4AD1AA..0x4AD1BF`: `movss xmm3,[edi+0xC]`; `mulss xmm1,xmm3`; `+= [edi+0x18]`).
    /// Масштабирует орбиту, сдвиг и зум-перетаскивание, но не колесо. Дефолт `1.7` ({ДИЗ} `sub_4908A0`, `0x3fd9999a`).
    /// Ползунок настроек действует сразу (`sub_4AD680`): поле обновляет [`GameScene::refresh_live_settings`].
    pub(in crate::level::scene) mouse_sensitivity: f32,
    /// Какие из пяти клавиш-модификаторов зажаты в этом кадре — половина `byte_70DC88[DIK]` каждого предиката `UsualCursorAdviser` (`sub_56DCE0`, `sub_56DA30`, `sub_56D9D0`, `sub_56DCB0`, `sub_56DCD0`).
    /// Оригинал читает массив DirectInput; winit узнаёт о клавише из события, поэтому состояние защёлкивается. Через него достижимы `Use`, `Attack`, `Treatment`, `Rotate`, `Swap`.
    pub(in crate::level::scene) held_keys: cursor_manager::HeldKeys,
    /// YOLO «подвинуть» (E5): зажата ли клавиша `push_aside`. Вне [`cursor_manager::HeldKeys`] намеренно: тот строго по оригиналу (пять предикатов `UsualCursorAdviser`), а режим порта добавляется поверх цепочки ([`GameScene::push_mode_on`]).
    pub(in crate::level::scene) push_held: bool,
}

/// Зажатые кнопки мыши (защёлка фронтов `UiEvent`): левая, правая, средняя.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::level::scene) struct MouseButtons {
    pub(in crate::level::scene) left: bool,
    pub(in crate::level::scene) right: bool,
    pub(in crate::level::scene) middle: bool,
}

impl MouseButtons {
    /// Держится ли кнопка жеста камеры (орбита — правая, панорама — средняя): жест камеры владеет курсором.
    pub(in crate::level::scene) fn camera_gesture(self) -> bool {
        self.right || self.middle
    }
}
