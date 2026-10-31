//! Вход: удерживаемые клавиши и цифровые слоты героев.

use crate::level::scene::*;

#[derive(Default)]
pub(in crate::level::scene) struct PressedKeys {
    pub(in crate::level::scene) forward: bool,
    pub(in crate::level::scene) backward: bool,
    pub(in crate::level::scene) left: bool,
    pub(in crate::level::scene) right: bool,
    pub(in crate::level::scene) up: bool,
    pub(in crate::level::scene) down: bool,
    /// Удерживается любой из `ShiftLeft`/`ShiftRight`. Живёт ЗДЕСЬ, рядом с клавишами камеры, а не отдельным полем `GameScene`, чтобы [`Self::clear`] был ЕДИНСТВЕННЫМ местом сброса: отдельное поле `shift_held` не сбрасывалось при `UiEvent::Focused(false)` и `Escape`, и Alt-Tab с зажатым Shift оставлял его `true` навсегда.
    /// ⛔ Второй способ залипнуть — окно модального оверлея; закрыт в [`GpuScene::on_event`]: защёлка стоит ВЫШЕ вопроса и меню, потому что съеденное ими отпускание `clear()` не ловит. Флаг решает: `Shift`+стрелки — вращение камеры вместо панорамы ([`camera_input::CameraKeys`]), `Shift`+колесо — скорость вместо зума.
    pub(in crate::level::scene) shift: bool,
    /// `Tab` УДЕРЖИВАЕТСЯ — «показать подписи над головами». `{ДИЗ}` DIK `0x0F`, глобал `0x70DC97`; это привязка именно на удержание: `sub_547CC0(1, состояние)` пишет байт `ParadiseWorld+616`, а `sub_401950` читает его КАЖДЫЙ кадр отрисовки. Живёт рядом с `shift` по той же причине: потерянное отпускание (`Cmd`+`Tab`, окно поверх) иначе оставило бы подписи навсегда.
    pub(in crate::level::scene) tab: bool,
    /// `L` (DIK `0x26`) УДЕРЖИВАЕТСЯ — «Зоны видимости (Заж. L)», удерживаемая половина условия слоя конусов. `{ДИЗ}` пролог `sub_56A420`: `byte_70DCAE` = `0x70DC88 + 0x26` — тот же массив удерживаемых клавиш DirectInput, что у `Tab`; флаг слоя = ИЛИ с липким битом кнопки 9 ([`Sighting::zones_sticky`]): `((GameForm+40) & 2) != 0 || byte_70DCAE != 0` → `sub_547CC0(0, …)` КАЖДЫЙ кадр. «Нажатия» у оригинала нет: пока клавиша в массиве, конусы рисуются; потерянное отпускание не должно вешать их навсегда.
    pub(in crate::level::scene) l: bool,
}

impl PressedKeys {
    /// Те же шесть клавиш, как их читает `sub_402CF0`: ПОВОРОТ и НАКЛОН, а не оси свободного полёта. Сами клавиши камеры — оригинала ([`Self::set`]), здесь их смысл.
    pub(in crate::level::scene) fn camera_keys(&self) -> camera_input::CameraKeys {
        camera_input::CameraKeys {
            up: self.forward,
            down: self.backward,
            left: self.left,
            right: self.right,
            page_up: self.up,
            page_down: self.down,
            shift: self.shift,
        }
    }

    pub(in crate::level::scene) fn input(&self) -> CameraInput {
        CameraInput {
            forward: self.forward,
            backward: self.backward,
            left: self.left,
            right: self.right,
            up: self.up,
            down: self.down,
        }
    }

    /// Камера уехала с `WASDQE` на клавиши, которыми её ведёт ОРИГИНАЛ: `sub_56A420` читает четыре стрелки и `PageUp`/`PageDown` как УДЕРЖИВАЕМЫЕ и кормит ими `sub_402CF0`, `Shift` — множитель скорости; это восстановленная привязка, не выбор порта. Съехать пришлось: `W` у оригинала «встать», `S` «присесть», `E` «перезарядка» — три из шести букв камеры сидели на них. `A`, `D` и `Q` у оригинала не привязаны вовсе и убраны.
    pub(in crate::level::scene) fn set(
        &mut self,
        keymap: &SceneKeymap,
        code: KeyCode,
        pressed: bool,
    ) {
        // Модификатор не переназначается: его состояние приходит целиком из `UiEvent::Modifiers`.
        if matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight) {
            self.shift = pressed;
        }
        // Клавиши-состояния: что на какой клавише, решает раскладка (`kdrport_config/keys.cfg`, умолчания — клавиши оригинала). Проверок `repeat` нет.
        for id in keymap.ids_for(code) {
            match *id {
                "camera_up" => self.forward = pressed,
                "camera_down" => self.backward = pressed,
                "camera_left" => self.left = pressed,
                "camera_right" => self.right = pressed,
                "camera_raise" => self.up = pressed,
                "camera_lower" => self.down = pressed,
                "show_labels" => self.tab = pressed,
                // DIK 0x26 — удерживаемая половина конусов («Зоны видимости (Заж. L)», str_res.txt:297).
                "show_zones" => self.l = pressed,
                _ => {}
            }
        }
    }

    pub(in crate::level::scene) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Клавиша-модификатор: её состояние платформа присылает целиком (`UiEvent::Modifiers`), набор текста им не мешает (`Shift` — заглавные, `Ctrl` — сочетания консоли).
pub(in crate::level::scene) fn is_modifier_key(code: KeyCode) -> bool {
    matches!(
        code,
        KeyCode::AltLeft
            | KeyCode::AltRight
            | KeyCode::SuperLeft
            | KeyCode::SuperRight
            | KeyCode::ControlLeft
            | KeyCode::ControlRight
            | KeyCode::ShiftLeft
            | KeyCode::ShiftRight
    )
}

impl InputState {
    /// Защёлка одной клавиши в массивы удержания: клавиши-состояния раскладки ([`PressedKeys::set`]), пять модификаторов курсора, `push_aside`.
    ///
    /// `typing` — консоль открыта и забирает клавиатуру ({ВЫВ решение порта}: консоли у оригинала нет). Тогда НАЖАТИЕ не-модификатора не защёлкивается ни во что: набор `L`, `Tab`, `H`, `G`, `D`, стрелок не включает конусы, подписи, курсоры взлома/обмена, «подвинуть», камеру. Отпускание защёлкивается всегда — иначе клавиша, зажатая до открытия консоли, залипла бы.
    /// Одно место на все привязки: защёлка стоит выше модальных слоёв (`GameScene::latch_input`), и проверка по одной клавише у читателя пропускала новые.
    pub(in crate::level::scene) fn latch_key(
        &mut self,
        code: KeyCode,
        pressed: bool,
        typing: bool,
    ) {
        if pressed && typing && !is_modifier_key(code) {
            return;
        }
        self.pressed.set(&self.keymap, code, pressed);
        // Пять модификаторов, которые оригинал читает из массива УДЕРЖАНИЯ; `repeat` игнорируется.
        match code {
            KeyCode::AltLeft | KeyCode::AltRight => self.held_keys.alt = pressed,
            // Cmd — второй физический источник use_ (`HeldKeys::logo`): на macOS владелец привык к Cmd+клику из Wine-запусков (mac-драйвер шлёт Cmd как VK_MENU). Alt — родной модификатор (sub_56DCE0).
            KeyCode::SuperLeft | KeyCode::SuperRight => self.held_keys.logo = pressed,
            KeyCode::ControlLeft | KeyCode::ControlRight => self.held_keys.ctrl = pressed,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => self.held_keys.shift = pressed,
            _ => {}
        }
        // Удерживаемые клавиши курсора идут через раскладку (`hack_mode`, `swap_modifier`).
        if self.keymap.is(code, "hack_mode") {
            self.held_keys.hack = pressed;
        }
        if self.keymap.is(code, "swap_modifier") {
            self.held_keys.swap = pressed;
        }
        // YOLO «подвинуть» (E5): защёлка клавиши; действует, только пока включена галка ([`GameScene::push_mode_on`]).
        if self.keymap.is(code, "push_aside") {
            self.push_held = pressed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> InputState {
        InputState {
            keymap: SceneKeymap::default(),
            pressed: PressedKeys::default(),
            captured: false,
            os_pointer_shown: false,
            double_click: crate::level::double_click::DoubleClick::default(),
            frame_size: (0, 0),
            world_resolution: None,
            ui_scale: 1.0,
            cursor_screen: None,
            mouse: MouseButtons::default(),
            cursor_delta: (0.0, 0.0),
            mouse_sensitivity: 1.0,
            held_keys: cursor_manager::HeldKeys::default(),
            push_held: false,
        }
    }

    fn latched(input: &InputState) -> Vec<&'static str> {
        let p = &input.pressed;
        let h = &input.held_keys;
        [
            ("camera_up", p.forward),
            ("camera_down", p.backward),
            ("camera_left", p.left),
            ("camera_right", p.right),
            ("camera_raise", p.up),
            ("camera_lower", p.down),
            ("shift", p.shift),
            ("show_labels", p.tab),
            ("show_zones", p.l),
            ("alt", h.alt),
            ("logo", h.logo),
            ("ctrl", h.ctrl),
            ("held_shift", h.shift),
            ("hack_mode", h.hack),
            ("swap_modifier", h.swap),
            ("push_aside", input.push_held),
        ]
        .into_iter()
        .filter_map(|(name, on)| on.then_some(name))
        .collect()
    }

    /// Все назначаемые клавиши, кроме модификаторов.
    fn typing_keys() -> Vec<KeyCode> {
        options::keymap::KEY_NAMES
            .iter()
            .filter_map(|name| key_code(name))
            .filter(|code| !is_modifier_key(*code))
            .collect()
    }

    #[test]
    fn an_open_console_latches_no_key_press_into_the_game() {
        let mut input = input();
        let keys = typing_keys();
        assert!(keys.contains(&KeyCode::KeyL) && keys.contains(&KeyCode::Digit0));
        // Нажатия без отпусканий: держать всё сразу, как при наборе с наложением клавиш.
        for code in &keys {
            input.latch_key(*code, true, true);
        }
        assert_eq!(
            latched(&input),
            Vec::<&str>::new(),
            "набор в консоли не защёлкнул ни одной клавиши-состояния"
        );
        // Без консоли те же нажатия защёлкиваются: проверка выше не пустая.
        let mut world = self::input();
        for code in &keys {
            world.latch_key(*code, true, false);
        }
        let on = latched(&world);
        for id in [
            "show_zones",
            "show_labels",
            "hack_mode",
            "swap_modifier",
            "push_aside",
            "camera_up",
        ] {
            assert!(on.contains(&id), "без консоли {id} защёлкивается: {on:?}");
        }
    }

    #[test]
    fn a_key_held_before_the_console_opened_is_released_under_it() {
        let mut input = input();
        input.latch_key(KeyCode::KeyL, true, false);
        assert!(input.pressed.l);
        input.latch_key(KeyCode::KeyL, false, true);
        assert!(!input.pressed.l, "отпускание под консолью снимает защёлку");
    }

    #[test]
    fn modifiers_still_latch_under_the_console() {
        let mut input = input();
        input.latch_key(KeyCode::ShiftLeft, true, true);
        input.latch_key(KeyCode::ControlLeft, true, true);
        assert!(input.held_keys.shift && input.held_keys.ctrl && input.pressed.shift);
    }
}
