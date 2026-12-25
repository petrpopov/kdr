//! Раскладка клавиш уровня: имена действий реестра ([`options::keymap`]) → коды winit.
//!
//! Реестр и файл `keys.cfg` (в профиле выбранной установки, до переноса — `kdrport_config/keys.cfg` игры) живут в крейте `options` (их читает и окно `kdrport-options`);
//! здесь они один раз при сборке сцены превращаются в таблицу «код клавиши → действия». Умолчания
//! реестра дают прежнюю, зашитую в код раскладку; нет файла — они и действуют. Новая раскладка
//! подхватывается со следующей загрузки уровня.
use std::collections::HashMap;
use winit::keyboard::KeyCode;

/// Раскладка сцены: клавиша → имена действий в порядке реестра (при споре выигрывает первое).
#[derive(Clone, Debug)]
pub(in crate::level::scene) struct SceneKeymap {
    by_key: HashMap<KeyCode, Vec<&'static str>>,
    #[cfg(any(target_os = "macos", test))]
    mac: Vec<CommandAlias>,
}

#[cfg(any(target_os = "macos", test))]
#[derive(Clone, Debug)]
struct CommandAlias {
    key: KeyCode,
    shift: bool,
    function: KeyCode,
    pressed: bool,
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
        Self {
            by_key,
            #[cfg(any(target_os = "macos", test))]
            mac: options::keymap::ACTIONS
                .iter()
                .filter_map(|def| {
                    let shortcut = keymap.mac_shortcut(def.id)?;
                    Some(CommandAlias {
                        key: key_code(shortcut.key)?,
                        shift: shortcut.shift,
                        function: key_code(def.default.first()?)?,
                        pressed: false,
                    })
                })
                .collect(),
        }
    }

    /// Обе границы жеста идут через обычные F-клавиши: в частности, подсказка
    /// обрабатывается при отпускании, даже если Cmd уже отпущен.
    #[cfg(any(target_os = "macos", test))]
    pub(in crate::level::scene) fn command_alias(
        &mut self,
        code: KeyCode,
        pressed: bool,
        repeat: bool,
        cmd: bool,
        shift: bool,
    ) -> KeyCode {
        let Some(alias) = self.mac.iter_mut().find(|alias| alias.key == code) else {
            return code;
        };
        if pressed && !repeat {
            alias.pressed = cmd && shift == alias.shift;
        }
        let mapped = alias.pressed;
        if !pressed {
            alias.pressed = false;
        }
        if mapped {
            alias.function
        } else {
            code
        }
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

    /// Цифровой ряд по умолчанию выбирает бойцов отряда `1`…`10`, `0` последним ({ДИЗ} `sub_569D80` читает `DIK_1` … `DIK_0`).
    #[test]
    fn the_digit_row_selects_squad_members_one_to_ten() {
        let keymap = SceneKeymap::default();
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
            assert_eq!(keymap.hero_slot(*code), Some(index as u8 + 1), "{code:?}");
        }
    }

    #[test]
    fn a_rebinding_moves_the_action() {
        let mut layout = options::Keymap::defaults();
        layout.set("run", &["KeyU"]);
        let keymap = SceneKeymap::from_keymap(&layout);
        assert!(keymap.is(KeyCode::KeyU, "run"));
        assert!(keymap.ids_for(KeyCode::KeyR).is_empty());
    }
    #[test]
    fn mac_cmd_shortcuts_preserve_plain_keys_and_custom_bindings() {
        let mut map = SceneKeymap::default();
        for (physical, shift, expected) in [
            (KeyCode::KeyS, true, KeyCode::F5),
            (KeyCode::KeyL, true, KeyCode::F9),
            (KeyCode::Slash, false, KeyCode::F1),
        ] {
            assert_eq!(
                map.command_alias(physical, true, false, false, shift),
                physical
            );
            assert_eq!(
                map.command_alias(physical, true, false, true, shift),
                expected
            );
            assert_eq!(
                map.command_alias(physical, false, false, false, false),
                expected
            );
            assert_eq!(
                map.command_alias(physical, false, false, false, false),
                physical
            );
        }
        assert_eq!(
            map.command_alias(KeyCode::KeyS, true, false, true, false),
            KeyCode::KeyS
        );
        let mut keys = options::Keymap::defaults();
        keys.set("quick_save", &["F6"]);
        assert_eq!(
            SceneKeymap::from_keymap(&keys).command_alias(KeyCode::KeyS, true, false, true, true),
            KeyCode::KeyS
        );
    }
}
