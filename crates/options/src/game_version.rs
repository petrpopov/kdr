//! Версия игры в каталоге — для подписи установки в окне настроек и окне выбора папки
//! («КДР ремастер 2.05»). {ДАН}:
//! * **КДР ремастер** — только по ресурсам: его exe — движок 1.64 без своей версии. Номер
//!   нарисован прямо на фоне главного меню (`Pictures/Interface/MainMenu/Interface.tga`, левый
//!   нижний угол: «ver. 2.04», «ver. 2.05»); текстом его нет нигде. Картинку узнаём по CRC-32 из
//!   оглавления пака (расшифровывать не надо), у распакованной установки — по CRC файла. У 2.1
//!   номера на картинке нет, но картинка своя — узнаётся так же. Незнакомая картинка — версии нет;
//! * **КДР доремастер и Власть Закона** — сначала exe в каталоге игры (распаковщик установщика
//!   кладёт только данные, поэтому exe может не быть), потом ресурсы. Строку «Ver. …» в левом
//!   нижнем углу меню собирает код, числа зашиты в exe ([`version_in_exe`]):
//!   - 1.64 (`polmis.exe` ВЗ, `sub_477CF0`): `"Ver. "`, затем `push dword [major]`,
//!     `push dword [minor]` — константы `.data` `1` и `64`;
//!   - доремастер (`game.exe`): `sprintf("Ver. %d.%0.2d.%0.3d", 1, 8, build)` — `push 8; push 1`
//!     прямо перед адресом формата;
//!
//!   по ресурсам: доремастер — старший пак обновления `upd1_NN.pak` даёт «1.NN» (так версии
//!   названы в `history.txt` и `patch_1.08.0.txt`); у ВЗ номера в ресурсах нет — версии нет.
//!
//! Третье число строки «Ver.» (сборка) у обоих exe лежит в неинициализированной памяти — в
//! подпись не идёт. {ВЫВ ПОРТА}: в оригиналах такой подписи в окне настроек нет.
use crate::game_kind::{data_dir, GameKind};
use std::path::Path;

/// Путь фона главного меню ремастера внутри пака (сравнение без учёта регистра).
const REMASTER_MENU_IMAGE: &str = "pictures/interface/mainmenu/interface.tga";

/// CRC-32 фона главного меню ремастера → версия.
const REMASTER_MENU_CRC: &[(u32, &str)] = &[
    (0xa9c7_7dd1, "2.04"),
    (0x1848_337d, "2.05"),
    (0x5d04_7e21, "2.1"),
];

/// Версия игры `game` в каталоге `root`; `None` — в данных её нет или данные незнакомы.
#[must_use]
pub fn detect_version(root: &Path, game: GameKind) -> Option<String> {
    match game {
        GameKind::KdrRemaster => remaster_version(root),
        GameKind::PreRemaster18 => exe_version(root).or_else(|| preremaster_version(root)),
        GameKind::PowerOfLaw => exe_version(root),
        GameKind::Unknown => None,
    }
}

/// Первый `*.exe` в корне каталога (по порядку имён), в котором нашлась строка версии меню.
fn exe_version(root: &Path) -> Option<String> {
    let mut exes: Vec<_> = std::fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                && !path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("._"))
        })
        .collect();
    exes.sort();
    exes.iter().find_map(|exe| cached_version_in_exe(exe))
}

/// [`version_in_exe`] по файлу, с кешем на процесс: версию спрашивают и запуск, и игра, а разбор exe — десятки миллисекунд. Ключ — путь, размер и время изменения: заменённый exe читается заново.
fn cached_version_in_exe(exe: &Path) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    type Key = (std::path::PathBuf, u64, Option<std::time::SystemTime>);
    static CACHE: OnceLock<Mutex<HashMap<Key, Option<String>>>> = OnceLock::new();
    let meta = std::fs::metadata(exe).ok()?;
    let key = (exe.to_path_buf(), meta.len(), meta.modified().ok());
    let cache = CACHE.get_or_init(Mutex::default);
    if let Some(hit) = cache.lock().ok()?.get(&key) {
        return hit.clone();
    }
    let version = version_in_exe(&std::fs::read(exe).ok()?);
    cache.lock().ok()?.insert(key, version.clone());
    version
}

/// Секция PE-образа: адрес в памяти, размер и смещение сырых данных в файле.
struct Section {
    va: u32,
    raw_size: u32,
    raw_offset: u32,
}

/// Минимальный разбор PE x86: база образа и секции.
fn pe_sections(image: &[u8]) -> Option<(u32, Vec<Section>)> {
    let u16_at = |o: usize| Some(u16::from_le_bytes(image.get(o..o + 2)?.try_into().ok()?));
    let u32_at = |o: usize| Some(u32::from_le_bytes(image.get(o..o + 4)?.try_into().ok()?));
    if image.get(..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(0x3c)? as usize;
    if image.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let count = usize::from(u16_at(pe + 6)?);
    let optional = usize::from(u16_at(pe + 20)?);
    let base = u32_at(pe + 24 + 28)?;
    let table = pe + 24 + optional;
    let sections = (0..count)
        .map(|i| {
            let s = table + 40 * i;
            Some(Section {
                va: u32_at(s + 12)?,
                raw_size: u32_at(s + 16)?,
                raw_offset: u32_at(s + 20)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some((base, sections))
}

/// Версия из строки меню «Ver. …», собранной кодом exe (см. модуль): «major.minor» с младшим
/// числом в два знака, как в самой строке («1.64», «1.08»). `None` — не PE или узор не найден.
fn version_in_exe(image: &[u8]) -> Option<String> {
    let (base, sections) = pe_sections(image)?;
    let file_to_va = |offset: usize| {
        let offset = u32::try_from(offset).ok()?;
        sections
            .iter()
            .find(|s| (s.raw_offset..s.raw_offset + s.raw_size).contains(&offset))
            .map(|s| base + s.va + offset - s.raw_offset)
    };
    // Значение инициализированного dword по адресу в памяти.
    let dword_at_va = |va: u32| {
        let rva = va.checked_sub(base)?;
        let s = sections
            .iter()
            .find(|s| (s.va..s.va + s.raw_size).contains(&rva))?;
        let o = (s.raw_offset + rva - s.va) as usize;
        Some(u32::from_le_bytes(image.get(o..o + 4)?.try_into().ok()?))
    };
    let format = |major: u32, minor: u32| {
        (major < 100 && minor < 100).then(|| format!("{major}.{minor:02}"))
    };
    // `push imm32` с адресом строки `text` (с нулём в конце и нулём перед ней), по всем вхождениям.
    let pushes_of = |text: &[u8]| -> Vec<usize> {
        let mut found = Vec::new();
        for at in find_all(image, text) {
            if at == 0 || image[at - 1] != 0 {
                continue;
            }
            let Some(va) = file_to_va(at) else { continue };
            let mut push = vec![0x68];
            push.extend_from_slice(&va.to_le_bytes());
            found.extend(find_all(image, &push));
        }
        found
    };
    // Доремастер: `push minor; push major; push "Ver. %d.%0.2d.%0.3d"`.
    for at in pushes_of(b"Ver. %d.%0.2d.%0.3d\0") {
        if let Some([0x6a, minor, 0x6a, major]) = at.checked_sub(4).and_then(|o| image.get(o..at)) {
            if let Some(version) = format(u32::from(*major), u32::from(*minor)) {
                return Some(version);
            }
        }
    }
    // 1.64: `push "Ver. "`, дальше две `push dword ptr [адрес]` — major и minor.
    for at in pushes_of(b"Ver. \0") {
        let window = image.get(at..(at + 0x80).min(image.len()))?;
        let values: Vec<u32> = find_all(window, &[0xff, 0x35])
            .into_iter()
            .take(2)
            .filter_map(|k| {
                let addr = window.get(k + 2..k + 6)?;
                dword_at_va(u32::from_le_bytes(addr.try_into().ok()?))
            })
            .collect();
        if let [major, minor] = values[..] {
            if let Some(version) = format(major, minor) {
                return Some(version);
            }
        }
    }
    None
}

/// Все смещения `needle` в `haystack`.
fn find_all(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() {
        return Vec::new();
    }
    memchr::memmem::find_iter(haystack, needle).collect()
}

fn remaster_version(root: &Path) -> Option<String> {
    let mut crcs = menu_image_crcs_in_paks(root);
    crcs.extend(menu_image_crc_on_disk(root));
    crcs.into_iter().find_map(|crc| {
        REMASTER_MENU_CRC
            .iter()
            .find(|(known, _)| *known == crc)
            .map(|(_, version)| (*version).to_owned())
    })
}

/// CRC фона меню из оглавления каждого пака `Data/`, где он есть. Фон бывает не в одном паке:
/// `datavz.pak` ремастера несёт фон Власти Закона, поэтому решает не первый пак, а знакомый CRC.
fn menu_image_crcs_in_paks(root: &Path) -> Vec<u32> {
    let Some(dir) = data_dir(root) else {
        return Vec::new();
    };
    let Ok(listing) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paks: Vec<_> = listing
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pak"))
                && !path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("._"))
        })
        .collect();
    paks.sort();
    paks.iter()
        .filter_map(|pak| {
            let reader = mll_fs::PakReader::open_lazy(pak.to_str()?, "").ok()?;
            reader
                .entries()
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(REMASTER_MENU_IMAGE))
                .map(|e| e.crc32)
        })
        .collect()
}

/// Распакованная установка: файл фона меню на диске.
fn menu_image_crc_on_disk(root: &Path) -> Option<u32> {
    let mut path = root.to_path_buf();
    for part in REMASTER_MENU_IMAGE.split('/') {
        let exact = path.join(part);
        path = if exact.exists() {
            exact
        } else {
            std::fs::read_dir(&path)
                .ok()?
                .filter_map(Result::ok)
                .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))?
                .path()
        };
    }
    Some(mll_fs::crc32::crc32(&std::fs::read(path).ok()?))
}

/// Старший `upd1_NN.pak` в `data/` → «1.NN».
fn preremaster_version(root: &Path) -> Option<String> {
    std::fs::read_dir(data_dir(root)?)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let minor = name.strip_prefix("upd1_")?.strip_suffix(".pak")?;
            (minor.len() == 2 && minor.bytes().all(|b| b.is_ascii_digit()))
                .then(|| minor.to_owned())
        })
        .max()
        .map(|minor| format!("1.{minor}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kdr-game-version-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn preremaster_takes_the_highest_update_pak() {
        let root = scratch("pc18");
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        for name in [
            "res.pak",
            "upd1_04.pak",
            "UPD1_08.pak",
            "upd1_06.pak",
            "upd1_x.pak",
        ] {
            std::fs::write(data.join(name), b"").unwrap();
        }
        assert_eq!(
            detect_version(&root, GameKind::PreRemaster18).as_deref(),
            Some("1.08")
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn no_data_gives_no_version() {
        let root = scratch("empty");
        for game in GameKind::KNOWN {
            assert_eq!(detect_version(&root, game), None, "{game}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Распакованный ремастер с незнакомой картинкой меню: версия не угадывается.
    #[test]
    fn an_unknown_menu_image_gives_no_remaster_version() {
        let root = scratch("unpacked");
        let dir = root.join("Pictures/Interface/MainMenu");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Interface.tga"), b"not the menu").unwrap();
        assert_eq!(detect_version(&root, GameKind::KdrRemaster), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Установки владельца (переменные окружения): ремастер из `KDR_REMASTER_DIR` даёт
    /// версию из таблицы, доремастер из `KDR_PC18_DIR` — «1.NN». Без переменных тест молчит.
    #[test]
    fn real_installs_report_a_version() {
        if let Ok(dir) = std::env::var("KDR_REMASTER_DIR") {
            let version = detect_version(Path::new(&dir), GameKind::KdrRemaster);
            assert!(
                REMASTER_MENU_CRC
                    .iter()
                    .any(|(_, v)| Some(*v) == version.as_deref()),
                "{dir}: {version:?}"
            );
        }
        if let Ok(dir) = std::env::var("KDR_PC18_DIR") {
            let version = detect_version(Path::new(&dir), GameKind::PreRemaster18);
            assert!(version.is_some_and(|v| v.starts_with("1.")), "{dir}");
        }
        if let Ok(dir) = std::env::var("KDR_STOCK_DIR") {
            let version = detect_version(Path::new(&dir), GameKind::PowerOfLaw);
            // Exe ВЗ может и не лежать (установка из распаковщика), но если лежит — это 1.64.
            if exe_version(Path::new(&dir)).is_some() {
                assert_eq!(version.as_deref(), Some("1.64"), "{dir}");
            }
        }
    }

    #[test]
    fn not_an_exe_gives_no_version() {
        assert_eq!(version_in_exe(b""), None);
        assert_eq!(version_in_exe(b"MZ not a pe image"), None);
    }
}
