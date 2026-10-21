//! Раскладка клавиш уровня: имена действий реестра ([`options::keymap`]) → коды winit.
//!
//! Реестр и файл `keys.cfg` (общий для всех игр в папке пользователя KDRPort, до переноса — `kdrport_config/keys.cfg` игры) живут в крейте `options` (их читает и окно `kdrport-options`);
//! здесь они один раз при сборке сцены превращаются в таблицу «код клавиши → действия». Умолчания
//! реестра дают прежнюю, зашитую в код раскладку; нет файла — они и действуют. Новая раскладка
//! подхватывается со следующей загрузки уровня.
use std::collections::HashMap;
use winit::keyboard::KeyCode;

/// Раскладка сцены: клавиша → имена действий в порядке реестра (при споре выигрывает первое).
#[derive(Clone, Debug)]
pub(in crate::level::scene) struct SceneKeymap {
    by_key: HashMap<KeyCode, Vec<&'static str>>,
}

impl Default for SceneKeymap {
    fn default() -> Self {
        Self::from_keymap(&options::Keymap::defaults())
    }
}

impl SceneKeymap {
    /// Читает `keys.cfg` ([`crate::core::config::keys_file_path`]); нет файла — умолчания реестра. Тесты и стенды (запись настроек не включена) файл машины не читают: раскладка у них — умолчания.
    pub(in crate::level::scene) fn load() -> Self {
        if !crate::core::config::writes_enabled() {
            return Self::default();
        }
        Self::from_keymap(&options::Keymap::load(
            &crate::core::config::keys_file_path(),
        ))
    }

    pub(in crate::level::scene) fn from_keymap(keymap: &options::Keymap) -> Self {
        let mut by_key: HashMap<KeyCode, Vec<&'static str>> = HashMap::new();
        for def in options::keymap::ACTIONS.iter().filter(|def| def.live) {
            for name in keymap.keys(def.id) {
                if let Some(code) = key_code(name) {
                    by_key.entry(code).or_default().push(def.id);
                }
            }
        }
        Self { by_key }
    }

    /// Действия, висящие на клавише (в порядке реестра).
    pub(in crate::level::scene) fn ids_for(&self, code: KeyCode) -> &[&'static str] {
        self.by_key.get(&code).map_or(&[], Vec::as_slice)
    }

    /// Клавиша назначена действию.
    pub(in crate::level::scene) fn is(&self, code: KeyCode, id: &str) -> bool {
        self.ids_for(code).contains(&id)
    }

    /// ≙ `sub_569D80` (`0x569D80`): цифровой ряд выбирает бойца отряда. Что привязка оригинала, а не догадка, видно по байтам: `sub_569D80` читает `byte_70DB8A` … `byte_70DB93`, то есть `byte_70DB88 + 0x02` … `+ 0x0B` — ровно `DIK_1` … `DIK_0` (умолчания `hero_slot_1` … `hero_slot_10`). Десять клавиш, `0` последней; выдаваемый слот 1-базный, как у [`GameScene::squad_member_index`].
    pub(in crate::level::scene) fn hero_slot(&self, code: KeyCode) -> Option<u8> {
        self.ids_for(code)
            .iter()
            .find_map(|id| id.strip_prefix("hero_slot_")?.parse().ok())
    }
}

/// Имя из [`options::keymap::KEY_NAMES`] → код winit (имена совпадают с `Debug` кода; сверяет тест).
pub(in crate::level::scene) fn key_code(name: &str) -> Option<KeyCode> {
    KEY_TABLE
        .iter()
        .find_map(|(known, code)| (*known == name).then_some(*code))
}

macro_rules! key_table {
    ($($code:ident),* $(,)?) => {
        &[$((stringify!($code), KeyCode::$code)),*]
    };
}

const KEY_TABLE: &[(&str, KeyCode)] = key_table![
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    PageUp,
    PageDown,
    Home,
    End,
    Insert,
    Delete,
    Backspace,
    Tab,
    Enter,
    Space,
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Backquote,
    Comma,
    Period,
    Slash,
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    NumpadAdd,
    NumpadSubtract,
    NumpadMultiply,
    NumpadDivide,
    NumpadDecimal,
    NumpadEnter,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_registry_key_name_is_a_winit_key() {
        let table: Vec<_> = KEY_TABLE.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            table,
            options::keymap::KEY_NAMES,
            "таблица и реестр расходятся"
        );
        for (name, code) in KEY_TABLE {
            assert_eq!(&format!("{code:?}"), name);
        }
    }

    /// Умолчания реестра = раскладка, которая до D1 была зашита в код ({ДИЗ} DIK-таблица `sub_56A420` и добавки порта).
    #[test]
    fn defaults_are_exactly_the_old_hardcoded_layout() {
        let keymap = SceneKeymap::default();
        let old: &[(KeyCode, &str)] = &[
            (KeyCode::Enter, "end_turn"),
            (KeyCode::NumpadEnter, "end_turn"),
            (KeyCode::KeyR, "run"),
            (KeyCode::KeyC, "bring_walker"),
            (KeyCode::KeyW, "stand_up"),
            (KeyCode::KeyE, "reload"),
            (KeyCode::Slash, "aimshot"),
            (KeyCode::Period, "snapshot"),
            (KeyCode::Comma, "autoshot"),
            (KeyCode::Home, "roofs"),
            (KeyCode::NumpadAdd, "messages_expand"),
            (KeyCode::NumpadSubtract, "messages_collapse"),
            (KeyCode::KeyN, "next_squad"),
            (KeyCode::KeyJ, "journal"),
            (KeyCode::KeyM, "menu"),
            (KeyCode::F5, "quick_save"),
            (KeyCode::F9, "quick_load"),
            (KeyCode::KeyI, "inventory"),
            (KeyCode::KeyB, "fast_access"),
            (KeyCode::BracketLeft, "prev_item"),
            (KeyCode::BracketRight, "next_item"),
            (KeyCode::Space, "center_camera"),
            (KeyCode::KeyF, "reset_camera"),
            (KeyCode::KeyT, "tactical_cursor"),
            (KeyCode::KeyY, "person_camera"),
            (KeyCode::KeyH, "hack_mode"),
            (KeyCode::KeyK, "medikit"),
            (KeyCode::KeyD, "push_aside"),
            (KeyCode::Equal, "squad_columns_show"),
            (KeyCode::Minus, "squad_columns_hide"),
            (KeyCode::KeyQ, "god_squad"),
            (KeyCode::KeyO, "cheat_mp"),
            (KeyCode::ArrowUp, "camera_up"),
            (KeyCode::ArrowDown, "camera_down"),
            (KeyCode::ArrowLeft, "camera_left"),
            (KeyCode::ArrowRight, "camera_right"),
            (KeyCode::PageUp, "camera_raise"),
            (KeyCode::PageDown, "camera_lower"),
            (KeyCode::Tab, "show_labels"),
            (KeyCode::KeyL, "show_zones"),
            (KeyCode::KeyG, "swap_modifier"),
            (KeyCode::F1, "helper_hint"),
            (KeyCode::F11, "scene_dump"),
            (KeyCode::KeyU, "fps_overlay"),
            (KeyCode::Backquote, "console_toggle"),
            (KeyCode::Backslash, "scene_dump"),
        ];
        for (code, id) in old {
            assert_eq!(keymap.ids_for(*code), [*id], "{code:?}");
        }
        // `Z` -- подбор; та же буква с Ctrl -- отмена хода (YOLO), они разведены флагом `ctrl` в реестре.
        assert_eq!(keymap.ids_for(KeyCode::KeyZ), ["pick_up", "undo_move"]);
        // `S` -- сесть/встать; Ctrl+S -- уплотнить инвентарь (YOLO).
        assert_eq!(keymap.ids_for(KeyCode::KeyS), ["crouch", "sort_inventory"]);
        // `P` -- статистика (YOLO), Ctrl+P -- «управлять любым»; Ctrl+X -- инспектор гекса (отладка).
        assert_eq!(
            keymap.ids_for(KeyCode::KeyP),
            ["stats_overlay", "possess_any"]
        );
        assert_eq!(keymap.ids_for(KeyCode::KeyX), ["hex_inspector"]);
        // `A` -- здоровье 999 (отладка), Ctrl+A -- весь отряд (YOLO «группа отряда»).
        assert_eq!(
            keymap.ids_for(KeyCode::KeyA),
            ["select_all", "cheat_health"]
        );
        let digits = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
            KeyCode::Digit0,
        ];
        for (index, code) in digits.iter().enumerate() {
            assert_eq!(keymap.hero_slot(*code), Some(index as u8 + 1));
        }
        let bound: usize = keymap.by_key.values().map(Vec::len).sum();
        assert_eq!(
            bound,
            old.len() + digits.len() + 9, // + `Z`, `P`, `A`, `S` (по два действия, `A` с `select_all`, `S` с `sort_inventory`) и Ctrl+X
            "лишних клавиш в умолчаниях нет"
        );
    }

    #[test]
    fn a_rebinding_moves_the_action() {
        let mut layout = options::Keymap::defaults();
        layout.set("run", &["KeyU"]);
        let keymap = SceneKeymap::from_keymap(&layout);
        assert!(keymap.is(KeyCode::KeyU, "run"));
        assert!(keymap.ids_for(KeyCode::KeyR).is_empty());
    }
}
