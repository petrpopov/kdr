//! `Settings` — модель окна `Options`: значения ВСЕХ ключей каталога ([`crate::catalog`]) плюс чужие
//! ключи файла, которые не теряются при записи.
//!
//! Отличие от [`crate::Config`] (реконструкция писателя `Options.exe` на 34 ключа, служит эталоном
//! для оракула): `Config` при сохранении ТЕРЯЕТ 22 ключа игры (`game.movies`, `game.hidden_movement.*`,
//! `game.sound.*`), а новый `Options` пишет файл так же, как игра (`sub_48F120`): все ключи реестра (без снятых с поддержки) и порт-ключи
//! по алфавиту, `key "value"\r\n`, дробные с шестью знаками. Чужие ключи (их знает только более новая
//! игра или рукотворная правка) остаются в файле как есть (сырой текст значения).
use crate::catalog::{self, Kind, Value, OPTIONS};
use crate::port_config::Scope;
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
            settings.set_raw(key, crate::catalog::upgrade_autosave_name_template(key, raw));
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
        self.serialize_in(Scope::All)
    }

    /// [`Self::serialize`] только для ключей `scope` (файл игры без `port.*`, отдельный файл — только они).
    #[must_use]
    pub fn serialize_in(&self, scope: Scope) -> String {
        let mut lines: BTreeMap<&str, String> = BTreeMap::new();
        for (key, value) in self.values.iter().filter(|(key, _)| scope.contains(key)) {
            let text = match value {
                Value::Int(v) => v.to_string(),
                Value::Float(v) => format!("{v:.6}"),
                Value::Text(v) => v.clone(),
            };
            lines.insert(key, text);
        }
        for (key, raw) in self.extras.iter().filter(|(key, _)| scope.contains(key)) {
            lines.insert(key, raw.clone());
        }
        let mut out = String::new();
        for (key, value) in lines {
            out.push_str(&format!("{key} \"{value}\"\r\n"));
        }
        out
    }

    /// Имена ключей, значение которых у `self` отличается от `baseline` (добавленные, изменённые и убранные чужие ключи тоже).
    #[must_use]
    pub fn changed_keys(&self, baseline: &Self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .values
            .iter()
            .filter(|(key, value)| baseline.values.get(*key) != Some(*value))
            .map(|(key, _)| (*key).to_owned())
            .collect();
        for (key, raw) in &self.extras {
            if baseline.extras.get(key) != Some(raw) {
                keys.push(key.clone());
            }
        }
        keys.sort();
        keys
    }

    /// Слияние для записи: `current` (свежее содержимое файла) плюс ТОЛЬКО ключи, которые окно изменило
    /// относительно `baseline` (то, что оно прочитало или записало в прошлый раз). Остальное
    /// остаётся таким, каким его оставил кто-то другой (игра при выходе, ручная правка): окно,
    /// открытое давно, не затирает чужие свежие значения своими устаревшими.
    #[must_use]
    pub fn merged_onto(&self, baseline: &Self, current: &Self) -> Self {
        self.merged_onto_in(baseline, current, Scope::All)
    }

    /// [`Self::merged_onto`] только по ключам `scope`.
    #[must_use]
    pub fn merged_onto_in(&self, baseline: &Self, current: &Self, scope: Scope) -> Self {
        let mut out = current.clone();
        for key in self
            .changed_keys(baseline)
            .into_iter()
            .filter(|key| scope.contains(key))
        {
            match catalog::find(&key) {
                Some(def) => {
                    out.values.insert(def.key, self.values[def.key].clone());
                }
                None => {
                    out.extras.insert(key.clone(), self.extras[&key].clone());
                }
            }
        }
        out
    }

    /// Пишет файл слиянием ([`Self::merged_onto`]) и возвращает то, что теперь лежит на диске.
    ///
    /// # Errors
    /// Ошибка ввода-вывода.
    pub fn save_merged(&self, path: &Path, baseline: &Self) -> std::io::Result<Self> {
        let merged = self.merged_onto(baseline, &Self::load(path));
        merged.save(path)?;
        Ok(merged)
    }

    /// Значения `port.*` берутся из `port` (профильный файл порта), прежние `port.*` (в том числе чужие) убираются.
    pub fn overlay_port(&mut self, port: &Self) {
        for (key, value) in &port.values {
            if Scope::Port.contains(key) {
                self.values.insert(key, value.clone());
            }
        }
        self.extras.retain(|key, _| !Scope::Port.contains(key));
        for (key, raw) in &port.extras {
            if Scope::Port.contains(key) {
                self.extras.insert(key.clone(), raw.clone());
            }
        }
    }

    /// Читает настройки из файла игры и, если есть профильный файл порта (`port`), берёт `port.*` из него
    /// (приоритет отдельного файла, см. [`crate::port_config`]).
    #[must_use]
    pub fn load_split(game: &Path, port: Option<&Path>) -> Self {
        let mut settings = Self::load(game);
        if let Some(port) = port.filter(|path| path.is_file()) {
            settings.overlay_port(&Self::load(port));
        }
        settings
    }

    /// [`Self::save_merged`] по двум файлам: ключи игры — в `game` (без `port.*`), `port.*` — в отдельный
    /// `port`. Без отдельного файла (`None`) — всё в `game`, как раньше. Возвращает то, что теперь на диске
    /// (в том же виде, что [`Self::load_split`]).
    ///
    /// # Errors
    /// Ошибка ввода-вывода.
    pub fn save_split(
        &self,
        game: &Path,
        port: Option<&Path>,
        baseline: &Self,
    ) -> std::io::Result<Self> {
        let Some(port) = port else {
            return self.save_merged(game, baseline);
        };
        let game_merged = self.merged_onto_in(baseline, &Self::load(game), Scope::Game);
        write_text(game, &game_merged.serialize_in(Scope::Game))?;
        let port_merged = self.merged_onto_in(baseline, &Self::load(port), Scope::Port);
        write_text(port, &port_merged.serialize_in(Scope::Port))?;
        let mut out = game_merged;
        out.overlay_port(&port_merged);
        Ok(out)
    }

    /// Размер окна/кадра — «по экрану» ([`crate::port_config::BY_SCREEN`]).
    #[must_use]
    pub fn window_by_screen(&self) -> bool {
        crate::port_config::size_is_by_screen(
            self.int(crate::port_config::WINDOW_WIDTH_KEY),
            self.int(crate::port_config::WINDOW_HEIGHT_KEY),
        )
    }

    /// Пишет файл, создавая каталог.
    ///
    /// # Errors
    /// Ошибка ввода-вывода.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_text(path, &self.serialize())
    }
}

fn write_text(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_autosave_name_defaults_upgrade_without_replacing_custom_templates() {
        for (key, old, expected) in [
            ("port.yolo.autosave_turn_name", "Ход DD.MM HH:mm", crate::catalog::AUTOSAVE_TURN_NAME_DEFAULT),
            ("port.yolo.autosave_level_name", "Карта DD.MM HH:mm", crate::catalog::AUTOSAVE_LEVEL_NAME_DEFAULT),
        ] {
            let settings = Settings::parse(&format!("{key} \"{old}\""));
            assert_eq!(settings.get(key), &Value::Text(expected.into()));
            let custom = Settings::parse(&format!("{key} \"Мой DD.MM HH:mm\""));
            assert_eq!(custom.get(key), &Value::Text("Мой DD.MM HH:mm".into()));
        }
    }

    #[test]
    fn defaults_write_every_registered_key_in_the_games_format() {
        let text = Settings::defaults().serialize();
        assert_eq!(
            text.lines().count(),
            catalog::OPTIONS.len(),
            "по строке на каждый ключ каталога"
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

    #[test]
    fn a_save_keeps_what_the_game_wrote_while_the_window_was_open() {
        let dir = std::env::temp_dir().join(format!("opt-merge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("system.cfg");
        // Окно открылось: игра ещё не писала.
        Settings::parse("game.movies \"1\"\r\ngame.type \"1\"\r\n")
            .save(&path)
            .unwrap();
        let baseline = Settings::load(&path);
        let mut window = baseline.clone();
        window.set("game.type", Value::Int(3));
        // Пока окно открыто, игра при выходе записала маску роликов и своё чужое ключ-значение.
        Settings::parse("game.movies \"7\"\r\ngame.type \"1\"\r\nfuture.key \"x\"\r\n")
            .save(&path)
            .unwrap();
        let written = window.save_merged(&path, &baseline).unwrap();
        let on_disk = Settings::load(&path);
        assert_eq!(on_disk, written);
        assert_eq!(on_disk.int("game.type"), 3, "правка окна легла");
        assert_eq!(on_disk.int("game.movies"), 7, "запись игры не затёрта");
        assert_eq!(
            on_disk.extras().get("future.key").map(String::as_str),
            Some("x")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_window_wins_only_on_keys_it_changed() {
        let baseline = Settings::parse("game.type \"1\"\r\ngame.mod \"a\"\r\n");
        let mut window = baseline.clone();
        window.set("game.mod", Value::Text("b".into()));
        let current = Settings::parse("game.type \"2\"\r\ngame.mod \"c\"\r\n");
        let merged = window.merged_onto(&baseline, &current);
        assert_eq!(merged.int("game.type"), 2, "чужое осталось");
        assert_eq!(merged.text("game.mod"), "b", "изменённое окном победило");
        assert_eq!(window.changed_keys(&baseline), vec!["game.mod".to_owned()]);
    }

    #[test]
    fn an_untouched_window_changes_nothing() {
        let baseline = Settings::parse("game.type \"1\"\r\n");
        let current = Settings::parse("game.type \"2\"\r\n");
        assert_eq!(baseline.merged_onto(&baseline, &current), current);
    }

    #[test]
    fn the_shared_port_file_wins_for_port_keys_and_takes_only_them() {
        let dir = std::env::temp_dir().join(format!("opt-split-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (game, port) = (dir.join("game/system.cfg"), dir.join("user/port.cfg"));
        Settings::parse(
            "game.type \"1\"\r\nport.window.width \"1600\"\r\nport.window.height \"1200\"\r\nport.yolo.enabled \"0\"\r\n",
        )
        .save(&game)
        .unwrap();
        // Без отдельного файла — всё из файла игры.
        assert_eq!(
            Settings::load_split(&game, Some(&port)).int("port.window.width"),
            1600
        );
        std::fs::create_dir_all(port.parent().unwrap()).unwrap();
        std::fs::write(
            &port,
            "port.window.width \"2560\"\r\nport.window.height \"1440\"\r\n",
        )
        .unwrap();
        let baseline = Settings::load_split(&game, Some(&port));
        assert_eq!(
            baseline.int("port.window.width"),
            2560,
            "отдельный файл главнее"
        );
        assert_eq!(baseline.int("game.type"), 1, "ключи игры — из файла игры");
        assert!(!baseline.flag("port.yolo.enabled"));

        let mut window = baseline.clone();
        window.set("game.type", Value::Int(3));
        window.set("port.yolo.enabled", Value::Int(1));
        let written = window.save_split(&game, Some(&port), &baseline).unwrap();
        assert_eq!(written, Settings::load_split(&game, Some(&port)));
        let game_text = std::fs::read_to_string(&game).unwrap();
        let port_text = std::fs::read_to_string(&port).unwrap();
        assert!(game_text.contains("game.type \"3\""));
        assert!(
            !game_text.contains("port."),
            "port.* из файла игры уходят: {game_text}"
        );
        assert!(port_text.contains("port.yolo.enabled \"1\""));
        assert!(port_text.contains("port.window.width \"2560\""));
        assert!(
            !port_text.contains("game."),
            "ключи игры в отдельный файл не идут"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zero_size_means_by_screen() {
        assert!(Settings::defaults().window_by_screen());
        assert!(
            !Settings::parse("port.window.width \"1920\"\r\nport.window.height \"1080\"\r\n")
                .window_by_screen()
        );
    }
}
