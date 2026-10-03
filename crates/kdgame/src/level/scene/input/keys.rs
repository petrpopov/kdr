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
    /// `Tab` УДЕРЖИВАЕТСЯ — «показать подписи над головами». `[ДИЗ]` DIK `0x0F`, глобал `0x70DC97`; это привязка именно на удержание: `sub_547CC0(1, состояние)` пишет байт `ParadiseWorld+616`, а `sub_401950` читает его КАЖДЫЙ кадр отрисовки. Живёт рядом с `shift` по той же причине: потерянное отпускание (`Cmd`+`Tab`, окно поверх) иначе оставило бы подписи навсегда.
    pub(in crate::level::scene) tab: bool,
    /// `L` (DIK `0x26`) УДЕРЖИВАЕТСЯ — «Зоны видимости (Заж. L)», удерживаемая половина условия слоя конусов. `[ДИЗ]` пролог `sub_56A420`: `byte_70DCAE` = `0x70DC88 + 0x26` — тот же массив удерживаемых клавиш DirectInput, что у `Tab`; флаг слоя = ИЛИ с липким битом кнопки 9 ([`GameScene::visibility_zones_sticky`]): `((GameForm+40) & 2) != 0 || byte_70DCAE != 0` → `sub_547CC0(0, …)` КАЖДЫЙ кадр. «Нажатия» у оригинала нет: пока клавиша в массиве, конусы рисуются; потерянное отпускание не должно вешать их навсегда.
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
    pub(in crate::level::scene) fn set(&mut self, code: KeyCode, pressed: bool) {
        match code {
            KeyCode::ArrowUp => self.forward = pressed,
            KeyCode::ArrowDown => self.backward = pressed,
            KeyCode::ArrowLeft => self.left = pressed,
            KeyCode::ArrowRight => self.right = pressed,
            KeyCode::PageUp => self.up = pressed,
            KeyCode::PageDown => self.down = pressed,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => self.shift = pressed,
            KeyCode::Tab => self.tab = pressed,
            // DIK 0x26 — удерживаемая половина конусов («Зоны видимости (Заж. L)», str_res.txt:297). Клавиша-состояние, не команда: проверок `repeat` нет.
            KeyCode::KeyL => self.l = pressed,
            _ => {}
        }
    }

    pub(in crate::level::scene) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// ≙ `sub_569D80` (`0x569D80`): цифровой ряд выбирает бойца отряда. Что привязка оригинала, а не догадка, видно по байтам: `sub_569D80` читает `byte_70DB8A` … `byte_70DB93`, то есть `byte_70DB88 + 0x02` … `+ 0x0B` — ровно `DIK_1` … `DIK_0`. Десять клавиш, `0` последней; выдаваемый слот 1-базный, как у [`GameScene::squad_member_index`].
pub(in crate::level::scene) fn digit_hero_slot(code: KeyCode) -> Option<u8> {
    match code {
        KeyCode::Digit1 => Some(1),
        KeyCode::Digit2 => Some(2),
        KeyCode::Digit3 => Some(3),
        KeyCode::Digit4 => Some(4),
        KeyCode::Digit5 => Some(5),
        KeyCode::Digit6 => Some(6),
        KeyCode::Digit7 => Some(7),
        KeyCode::Digit8 => Some(8),
        KeyCode::Digit9 => Some(9),
        KeyCode::Digit0 => Some(10),
        _ => None,
    }
}
