//! `Settings` — модель окна `Options`: значения ВСЕХ ключей каталога ([`crate::catalog`]) плюс чужие
//! ключи файла, которые не теряются при записи.
//!
//! Отличие от [`crate::Config`] (реконструкция писателя `Options.exe` на 34 ключа, служит эталоном
//! для оракула): `Config` при сохранении ТЕРЯЕТ 22 ключа игры (`game.movies`, `game.hidden_movement.*`,
//! `game.sound.*`), а новый `Options` пишет файл так же, как игра (`sub_48F120`): все ключи реестра (без снятых с поддержки) и порт-ключи
//! по алфавиту, `key "value"\r\n`, дробные с шестью знаками. Чужие ключи (их знает только более новая
//! игра или рукотворная правка) остаются в файле как есть (сырой текст значения).
use crate::catalog::{self, Kind, Value, OPTIONS};
use std::collections::BTreeMap;
use std::path::Path;

/// Значения настроек порта.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    values: BTreeMap<&'static str, Value>,
    /// Ключи файла, которых нет в каталоге: `имя -> сырое значение`.
    extras: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::defaults()
    }
}

impl Settings {
    /// Умолчания реестра игры (`sub_4908A0`) — то, что игра использует без файла.
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            values: OPTIONS
                .iter()
                .map(|def| (def.key, Value::from(def.default)))
                .collect(),
            extras: BTreeMap::new(),
        }
    }

    /// Разбирает текст `system.cfg` поверх умолчаний. Правила разбора те же, что у игры
    /// (`sub_48EFE0`/`sub_48F080`): ключ кончается на `=`/пробеле/табе/переводе строки, значение —
    /// первая пара `"…"` дальше; нет кавычки до конца буфера — разбор прекращается.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::defaults();
        let mut legacy_windowed: Option<i64> = None;
        let mut mode_seen = false;
        let bytes = text.as_bytes();
        let n = bytes.len();
        let mut i = 0usize;
        while i < n {
            while i < n && matches!(bytes[i], b'=' | b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            let key_start = i;
            while i < n && !matches!(bytes[i], b'=' | b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            if key_start == i {
                break;
            }
            let key = &text[key_start..i];
            let Some(open) = bytes[i..].iter().position(|b| *b == b'"') else {
                break;
            };
            let value_start = i + open + 1;
            let Some(close) = bytes[value_start..].iter().position(|b| *b == b'"') else {
                break;
            };
            let raw = &text[value_start..value_start + close];
            i = value_start + close + 1;
            match key {
                "system.video.windowed" => legacy_windowed = raw.trim().parse().ok(),
                "port.window.mode" => mode_seen = true,
                _ => {}
            }
            settings.set_raw(key, raw);
        }
        // {ОТСТ решение владельца} Файл прежнего порта нёс `system.video.windowed`: значение переезжает в режим окна, если режима в файле ещё нет.
        if let (false, Some(windowed)) = (mode_seen, legacy_windowed) {
            settings.set("port.window.mode", Value::Int(i64::from(windowed == 0)));
        }
        settings
    }

    /// Читает файл; нет файла или не читается — умолчания.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            // Файл игры — ASCII; чужие байты не должны ронять окно.
            Ok(bytes) => Self::parse(&String::from_utf8_lossy(&bytes)),
            Err(_) => Self::defaults(),
        }
    }

    fn set_raw(&mut self, key: &str, raw: &str) {
        let Some(def) = catalog::find(key) else {
            // Снятые с поддержки ключи не сохраняются как чужие: при записи они исчезают.
            if !catalog::RETIRED_KEYS.contains(&key) {
                self.extras.insert(key.to_owned(), raw.to_owned());
            }
            return;
        };
        let value = match def.kind {
            Kind::Float { .. } => Value::Float(raw.trim().parse().unwrap_or(0.0)),
            Kind::Text => Value::Text(raw.to_owned()),
            Kind::Bool | Kind::Int { .. } | Kind::Choice(_) => {
                Value::Int(raw.trim().parse().unwrap_or(0))
            }
        };
        self.values.insert(def.key, value);
    }

    /// Значение каталожного ключа.
    ///
    /// # Panics
    /// Если ключа нет в каталоге (ошибка вызывающего).
    #[must_use]
    pub fn get(&self, key: &str) -> &Value {
        let def = catalog::find(key).unwrap_or_else(|| panic!("ключа {key} нет в каталоге"));
        &self.values[def.key]
    }

    #[must_use]
    pub fn int(&self, key: &str) -> i64 {
        match self.get(key) {
            Value::Int(v) => *v,
            Value::Float(v) => *v as i64,
            Value::Text(_) => 0,
        }
    }

    #[must_use]
    pub fn float(&self, key: &str) -> f32 {
        match self.get(key) {
            Value::Float(v) => *v,
            Value::Int(v) => *v as f32,
            Value::Text(_) => 0.0,
        }
    }

    #[must_use]
    pub fn flag(&self, key: &str) -> bool {
        self.int(key) != 0
    }

    #[must_use]
    pub fn text(&self, key: &str) -> &str {
        match self.get(key) {
            Value::Text(v) => v,
            _ => "",
        }
    }

    /// Ставит значение каталожного ключа.
    ///
    /// # Panics
    /// Если ключа нет в каталоге.
    pub fn set(&mut self, key: &str, value: Value) {
        let def = catalog::find(key).unwrap_or_else(|| panic!("ключа {key} нет в каталоге"));
        self.values.insert(def.key, value);
    }

    /// Возвращает ключ к умолчанию реестра игры.
    pub fn reset(&mut self, key: &str) {
        if let Some(def) = catalog::find(key) {
            self.values.insert(def.key, Value::from(def.default));
        }
    }

    /// Ключ стоит на умолчании.
    #[must_use]
    pub fn is_default(&self, key: &str) -> bool {
        catalog::find(key).is_some_and(|def| self.values[def.key] == Value::from(def.default))
    }

    /// Чужие ключи файла (сохраняются при записи).
    #[must_use]
    pub fn extras(&self) -> &BTreeMap<String, String> {
        &self.extras
    }

    /// Текст `system.cfg`: как пишет игра (`sub_48F120`) — все ключи по алфавиту, `key "value"\r\n`.
    #[must_use]
    pub fn serialize(&self) -> String {
        let mut lines: BTreeMap<&str, String> = BTreeMap::new();
        for (key, value) in &self.values {
            let text = match value {
                Value::Int(v) => v.to_string(),
                Value::Float(v) => format!("{v:.6}"),
                Value::Text(v) => v.clone(),
            };
            lines.insert(key, text);
        }
        for (key, raw) in &self.extras {
            lines.insert(key, raw.clone());
        }
        let mut out = String::new();
        for (key, value) in lines {
            out.push_str(&format!("{key} \"{value}\"\r\n"));
        }
        out
    }

    /// Пишет файл, создавая каталог.
    ///
    /// # Errors
    /// Ошибка ввода-вывода.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.serialize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_write_every_registered_key_in_the_games_format() {
        let text = Settings::defaults().serialize();
        assert_eq!(
            text.lines().count(),
            56 - catalog::RETIRED_KEYS.len() + 28,
            "реестр игры (56 ключей) без снятых с поддержки и двадцать восемь порт-ключей"
        );
        assert!(text.contains("game.anispeed \"1.500000\"\r\n"));
        assert!(text.contains("game.mod \"\"\r\n"));
        assert!(
            !text.contains("game.player"),
            "снятый с поддержки ключ не пишется"
        );
    }

    #[test]
    fn a_round_trip_keeps_values_and_unknown_keys() {
        let mut settings = Settings::parse(
            "game.type \"0\"\r\nfuture.key \"keep me\"\r\nsystem.video.gamma \"1.250000\"\r\ngame.mod \"My Mod\"\r\n",
        );
        assert_eq!(settings.int("game.type"), 0);
        assert!((settings.float("system.video.gamma") - 1.25).abs() < 1e-6);
        assert_eq!(settings.text("game.mod"), "My Mod");
        assert_eq!(
            settings.extras().get("future.key").map(String::as_str),
            Some("keep me")
        );
        settings.set("game.type", Value::Int(3));
        let again = Settings::parse(&settings.serialize());
        assert_eq!(again, settings);
        assert!(again.serialize().contains("future.key \"keep me\""));
    }

    #[test]
    fn keys_the_old_options_exe_would_drop_survive() {
        // `Config` (писатель `Options.exe`) терял `game.movies` и `game.hidden_movement.*`.
        let settings = Settings::parse(
            "game.movies \"7\"\r\ngame.hidden_movement.enemy_related.move \"0\"\r\n",
        );
        let text = settings.serialize();
        assert!(text.contains("game.movies \"7\""));
        assert!(text.contains("game.hidden_movement.enemy_related.move \"0\""));
    }

    #[test]
    fn a_missing_quote_ends_the_parse_like_the_game() {
        let settings = Settings::parse("game.type \"1\"\r\ngame.anispeed 3\r\n");
        assert_eq!(settings.int("game.type"), 1);
        assert!((settings.float("game.anispeed") - 1.5).abs() < 1e-6);
    }

    #[test]
    fn a_legacy_windowed_key_moves_into_the_window_mode_and_is_not_kept() {
        let fullscreen = Settings::parse("system.video.windowed \"0\"\r\n");
        assert_eq!(fullscreen.int("port.window.mode"), 1);
        assert!(!fullscreen.extras().contains_key("system.video.windowed"));
        assert!(!fullscreen.serialize().contains("system.video.windowed"));
        let windowed = Settings::parse("system.video.windowed \"1\"\r\n");
        assert_eq!(windowed.int("port.window.mode"), 0);
        // Явный режим главнее старого ключа, в каком бы порядке они ни стояли.
        let both = Settings::parse("port.window.mode \"2\"\r\nsystem.video.windowed \"1\"\r\n");
        assert_eq!(both.int("port.window.mode"), 2);
    }

    #[test]
    fn reset_returns_the_registry_default() {
        let mut settings = Settings::parse("game.type \"0\"\r\n");
        assert!(!settings.is_default("game.type"));
        settings.reset("game.type");
        assert!(settings.is_default("game.type"));
    }
}
