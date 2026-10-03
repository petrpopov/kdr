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
    /// Either `ShiftLeft`/`ShiftRight` currently held -- lives HERE, alongside the camera
    /// keys, rather than as its own `GameScene` field (an earlier revision carried it separately as
    /// `shift_held`), so [`Self::clear`] is the ONE place that has to remember to reset it. That
    /// earlier revision cleared `pressed` on `UiEvent::Focused(false)` and `Escape` but never
    /// touched `shift_held` at either site -- an Alt-Tab away with Shift physically held left it
    /// stuck `true` forever. A field this struct's own `clear()` already covers cannot repeat that
    /// mistake.
    ///
    /// ⛔ **Второй способ залипнуть — окно модального оверлея**, и он закрыт не здесь, а в
    /// [`GpuScene::on_event`]: защёлка стоит ВЫШЕ вопроса и меню, потому что съеденное ими
    /// отпускание `clear()`-ом не ловится вовсе. Что этот флаг решает сегодня: `Shift`+стрелки —
    /// вращение камеры вместо панорамы ([`camera_input::CameraKeys`]), `Shift`+колесо — скорость
    /// вместо зума.
    pub(in crate::level::scene) shift: bool,
    /// `Tab` УДЕРЖИВАЕТСЯ — «показать подписи над головами».
    ///
    /// `[ДИЗ]` `recon-keyboard-bindings.md` §2.2: DIK `0x0F`, глобал `0x70DC97`, и это привязка
    /// именно на удержание, а не на нажатие: `sub_547CC0(1, состояние)` пишет байт
    /// `ParadiseWorld+616`, а `sub_401950` читает его КАЖДЫЙ кадр отрисовки. Живёт здесь, рядом с
    /// `shift`, по той же причине, что и он: [`Self::clear`] — единственное место, которое обязано
    /// помнить про сброс, и потерянное отпускание (`Cmd`+`Tab`, окно поверх) иначе оставило бы
    /// подписи висеть навсегда.
    pub(in crate::level::scene) tab: bool,
    /// `L` (DIK `0x26`) УДЕРЖИВАЕТСЯ — «Зоны видимости (Заж. L)»,
    /// hold-половина гейта конусов.
    ///
    /// `[ДИЗ]` `sub_56A420` пролог: `byte_70DCAE` = `0x70DC88 + 0x26` — тот же массив
    /// УДЕРЖИВАЕМЫХ клавиш DirectInput, что и у `Tab`, и итоговый флаг слоя конусов — ИЛИ
    /// с липким битом кнопки 9 ([`GameScene::visibility_zones_sticky`]):
    /// `((GameForm+40) & 2) != 0 || byte_70DCAE != 0` → `sub_547CC0(0, …)` КАЖДЫЙ кадр.
    /// Пересчёт — покадровый, поэтому в оригинале нет никакого «нажатия»: пока клавиша
    /// в массиве, конусы рисуются. Живёт рядом с `tab` по той же причине: потерянное
    /// отпускание не должно вешать конусы навсегда.
    pub(in crate::level::scene) l: bool,
}

impl PressedKeys {
    /// The same six keys, read the way `sub_402CF0` reads them — as PAN and TILT rather than as
    /// a free-fly axis set. M8 block 4 already moved the camera onto the original's keys
    /// ([`Self::set`]); this is the other half, the meaning of those keys.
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

    /// M8 block 4 moved the camera off `WASDQE` and onto the keys the ORIGINAL drives it with.
    ///
    /// `sub_56A420` reads the four arrows plus `PageUp`/`PageDown` as HELD keys and feeds them to
    /// `sub_402CF0`, with `Shift` as the speed modifier —
    /// so this is a recovered binding, not a port choice. It had to move: `W` is the original's
    /// "stand up", `S` its "crouch" and `E` its "reload", and three of the six camera letters were
    /// sitting on them.
    ///
    /// `A`, `D` and `Q` are bound to nothing in the original at all and are simply gone.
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
            // DIK 0x26 — hold-половина конусов («Зоны видимости (Заж. L)»,
            // str_res.txt:297). Клавиша-состояние, не команда: никаких `repeat`-проверок.
            KeyCode::KeyL => self.l = pressed,
            _ => {}
        }
    }

    pub(in crate::level::scene) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// M8 block 4, part C ≙ `sub_569D80` (`0x569D80`): the number row picks a squad member.
///
/// The proof that this is the original's own binding and not a guess is byte-level: `sub_569D80`
/// reads `byte_70DB8A` … `byte_70DB93`, which is `byte_70DB88 + 0x02` … `+ 0x0B` — exactly
/// `DIK_1` … `DIK_0`. Ten keys, `0` last, and the slot it hands out is 1-based like
/// [`GameScene::squad_member_index`]'s own.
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
