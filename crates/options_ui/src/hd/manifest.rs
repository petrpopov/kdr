//! Манифест HD-паков (`packs.json` в репозитории `petrpopov/kdrport-hd`): какая версия последняя и
//! где лежит архив каждой игры.
//!
//! ```json
//! {"version":"2026.11","packs":[{"game":"kdr","version":"2026.11","file":"kdrport-hd-kdr-2026.11.tar.zst",
//!   "url":"https://github.com/…/kdrport-hd-kdr-2026.11.tar.zst","sha256":"…","size":123,"files":1648}]}
//! ```
//!
//! Версия у каждого пака своя (`packs[].version`): выпуск одной игры не предлагает обновлять
//! остальные. Верхнее `version` — версия манифеста (самая свежая из паков); у пака без своего поля
//! (манифест старого вида, одна версия на все игры) версией считается она.
//!
//! Поле `parts` необязательно: если архив разбит на части (ограничение размера файла выпуска), там
//! список таких же объектов (`file`, `url`, `sha256`, `size`), а архив — их склейка по порядку. Тогда
//! `url` у самого пака не нужен, а `sha256` пака (если задан) — сумма всей склейки.
//! `layers` — самостоятельные архивы объектов; в отличие от `parts`, их нельзя склеивать.
use serde::Deserialize;

/// Весь манифест.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    /// Версия манифеста (самая свежая из паков), например `2026.11`; пакам без своей версии — их.
    pub version: String,
    pub packs: Vec<Pack>,
}

/// Архив одной игры.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pack {
    /// Игра: `kdr`, `pc18` или `vz` ([`options::GameKind::id`]).
    pub game: String,
    /// Версия пака; в старом манифесте поля нет — после [`Manifest::parse`] тут верхняя версия.
    #[serde(default)]
    pub version: String,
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
    /// Независимые общие и индивидуальные архивы игры.
    #[serde(default)]
    pub layers: Vec<Part>,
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
        let mut manifest: Self = serde_json::from_str(text)
            .map_err(|error| format!("список HD-паков не читается ({error})"))?;
        if manifest.version.trim().is_empty() {
            return Err("в списке HD-паков не указана версия".to_owned());
        }
        for pack in &mut manifest.packs {
            pack.validate()?;
            if pack.version.trim().is_empty() {
                pack.version.clone_from(&manifest.version);
            }
        }
        Ok(manifest)
    }

    /// Версия пака игры `game`, до которой стоит обновиться с установленной `installed` (метка
    /// версии на диске; `None` — пака нет или файлы положены вручную). `None` — пака в манифесте
    /// нет или установленная не старше.
    #[must_use]
    pub fn update_for(&self, game: &str, installed: Option<&str>) -> Option<&str> {
        let latest = self.pack_for(game)?.version.as_str();
        installed
            .is_none_or(|current| is_newer(latest, current))
            .then_some(latest)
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
        if !self.layers.is_empty() {
            self.layers.clone()
        } else if self.parts.is_empty() {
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
        if self.parts.is_empty() && self.layers.is_empty() {
            self.size
        } else {
            self.parts.iter().chain(&self.layers).map(|p| p.size).sum()
        }
    }

    fn validate(&self) -> Result<(), String> {
        let name = &self.file;
        if self.game.trim().is_empty() || !safe_file_name(name) {
            return Err(format!("HD-пак «{name}»: нет игры или кривое имя файла"));
        }
        if !self.layers.is_empty()
            && (!self.parts.is_empty() || !self.url.is_empty() || !self.sha256.is_empty())
        {
            return Err(format!("HD-пак «{name}»: смешаны разные форматы архивов"));
        }
        if self.parts.is_empty() && self.layers.is_empty() {
            check_part(name, &self.url, &self.sha256)?;
        } else {
            if !self.sha256.is_empty() && !is_sha256(&self.sha256) {
                return Err(format!("HD-пак «{name}»: кривая контрольная сумма"));
            }
            let mut names = std::collections::HashSet::new();
            for part in self.parts.iter().chain(&self.layers) {
                if !names.insert(part.file.to_ascii_lowercase()) {
                    return Err(format!("HD-пак «{name}»: повтор имени архива"));
                }
                if !safe_file_name(&part.file) {
                    return Err(format!("HD-пак «{name}»: кривое имя части «{}»", part.file));
                }
                check_part(&part.file, &part.url, &part.sha256)?;
            }
        }
        Ok(())
    }
}

/// `candidate` новее `current`: версии сравниваются по частям через точку (`2026.11` < `2027.01`,
/// `2026.9` < `2026.11`), числа — как числа, прочее — как строки. Равные версии не новее.
#[must_use]
pub fn is_newer(candidate: &str, current: &str) -> bool {
    use std::cmp::Ordering;
    let mut left = candidate.trim().split('.');
    let mut right = current.trim().split('.');
    loop {
        let order = match (left.next(), right.next()) {
            (None, None) => return false,
            (Some(_), None) => return true,
            (None, Some(_)) => return false,
            (Some(a), Some(b)) => match (a.parse::<u64>(), b.parse::<u64>()) {
                (Ok(a), Ok(b)) => a.cmp(&b),
                _ => a.cmp(b),
            },
        };
        if order != Ordering::Equal {
            return order == Ordering::Greater;
        }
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
