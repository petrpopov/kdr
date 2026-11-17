//! Манифест HD-паков (`packs.json` в репозитории `petrpopov/kdrport-hd`): какая версия последняя и
//! где лежит архив каждой игры.
//!
//! ```json
//! {"version":"2026.11","packs":[{"game":"kdr","file":"kdrport-hd-kdr-2026.11.tar.zst",
//!   "url":"https://github.com/…/kdrport-hd-kdr-2026.11.tar.zst","sha256":"…","size":123,"files":1648}]}
//! ```
//!
//! Поле `parts` необязательно: если архив разбит на части (ограничение размера файла выпуска), там
//! список таких же объектов (`file`, `url`, `sha256`, `size`), а архив — их склейка по порядку. Тогда
//! `url` у самого пака не нужен, а `sha256` пака (если задан) — сумма всей склейки.
use serde::Deserialize;

/// Весь манифест.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    /// Версия выпуска HD-ресурсов (одна на все игры), например `2026.11`.
    pub version: String,
    pub packs: Vec<Pack>,
}

/// Архив одной игры.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pack {
    /// Игра: `kdr`, `pc18` или `vz` ([`options::GameKind::id`]).
    pub game: String,
    /// Имя архива (`kdrport-hd-<игра>-<версия>.tar.zst`).
    pub file: String,
    #[serde(default)]
    pub url: String,
    /// sha256 архива, 64 шестнадцатеричных знака.
    #[serde(default)]
    pub sha256: String,
    /// Размер архива в байтах.
    #[serde(default)]
    pub size: u64,
    /// Сколько файлов внутри (для подписи).
    #[serde(default)]
    pub files: u64,
    /// Части разбитого архива по порядку; пусто — архив одним файлом.
    #[serde(default)]
    pub parts: Vec<Part>,
}

/// Один скачиваемый файл: весь архив или его часть.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Part {
    pub file: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
}

impl Manifest {
    /// Разбор и проверка `packs.json`. Ошибка — человеческим текстом.
    ///
    /// # Errors
    /// Не JSON нужного вида, пустая версия, у пака нет адреса или кривая сумма.
    pub fn parse(text: &str) -> Result<Self, String> {
        let manifest: Self = serde_json::from_str(text)
            .map_err(|error| format!("список HD-паков не читается ({error})"))?;
        if manifest.version.trim().is_empty() {
            return Err("в списке HD-паков не указана версия".to_owned());
        }
        for pack in &manifest.packs {
            pack.validate()?;
        }
        Ok(manifest)
    }

    /// Пак игры `game` (метка [`options::GameKind::id`]).
    #[must_use]
    pub fn pack_for(&self, game: &str) -> Option<&Pack> {
        self.packs.iter().find(|pack| pack.game == game)
    }
}

impl Pack {
    /// Что скачивать: части по порядку, а без частей — сам архив одним файлом.
    #[must_use]
    pub fn downloads(&self) -> Vec<Part> {
        if self.parts.is_empty() {
            vec![Part {
                file: self.file.clone(),
                url: self.url.clone(),
                sha256: self.sha256.clone(),
                size: self.size,
            }]
        } else {
            self.parts.clone()
        }
    }

    /// Полный размер скачивания (сумма частей, если они есть).
    #[must_use]
    pub fn total_size(&self) -> u64 {
        if self.parts.is_empty() {
            self.size
        } else {
            self.parts.iter().map(|part| part.size).sum()
        }
    }

    fn validate(&self) -> Result<(), String> {
        let name = &self.file;
        if self.game.trim().is_empty() || !safe_file_name(name) {
            return Err(format!("HD-пак «{name}»: нет игры или кривое имя файла"));
        }
        if self.parts.is_empty() {
            check_part(name, &self.url, &self.sha256)?;
        } else {
            if !self.sha256.is_empty() && !is_sha256(&self.sha256) {
                return Err(format!("HD-пак «{name}»: кривая контрольная сумма"));
            }
            for part in &self.parts {
                if !safe_file_name(&part.file) {
                    return Err(format!("HD-пак «{name}»: кривое имя части «{}»", part.file));
                }
                check_part(&part.file, &part.url, &part.sha256)?;
            }
        }
        Ok(())
    }
}

fn check_part(name: &str, url: &str, sha256: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(format!("HD-пак «{name}»: нет адреса для скачивания"));
    }
    if !is_sha256(sha256) {
        return Err(format!("HD-пак «{name}»: кривая контрольная сумма"));
    }
    Ok(())
}

/// 64 шестнадцатеричных знака.
#[must_use]
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Имя файла без каталогов: `*.part` кладётся рядом под этим именем, выход за каталог недопустим.
fn safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && !name.starts_with('.')
}
