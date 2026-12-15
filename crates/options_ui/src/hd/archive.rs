//! Проверка и распаковка HD-пака, установленные паки, удаление.
//!
//! Архив `.tar.zst` с корнем `<игра>/...` распаковывается во временный каталог рядом с местом
//! установки (`<корень HD>/.<игра>.unpacking`), туда же пишется метка версии
//! ([`options::paths::HD_VERSION_FILE`]), и только потом каталог переименовывается в
//! `<корень HD>/<игра>`: игра никогда не видит полураспакованный слой. Прежняя версия на время
//! замены отодвигается в `.<игра>.old` и удаляется после.
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use options::paths::{remove_tree_tolerant, HD_VERSION_FILE};

/// sha256 склейки файлов `paths` по порядку, шестнадцатеричной строкой в нижнем регистре;
/// `on_bytes(прочитано всего)` — ход.
///
/// # Errors
/// Файл не читается.
pub fn sha256_files(paths: &[PathBuf], on_bytes: &mut dyn FnMut(u64)) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    for path in paths {
        let mut file = File::open(path)?;
        loop {
            let read = file.read(&mut buf)?;
            if read == 0 {
                break;
            }
            hasher.update(&buf[..read]);
            total += read as u64;
            on_bytes(total);
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Сумма сошлась с ожидаемой (без учёта регистра).
#[must_use]
pub fn sha256_matches(actual: &str, expected: &str) -> bool {
    actual.eq_ignore_ascii_case(expected.trim())
}

/// Итог распаковки.
#[derive(Debug, PartialEq, Eq)]
pub enum Unpacked {
    /// Сколько файлов легло в `<корень>/<игра>`.
    Done(usize),
    Cancelled,
}

/// Временный каталог распаковки игры `game` в корне `root`.
fn staging_dir(root: &Path, game: &str) -> PathBuf {
    root.join(format!(".{game}.unpacking"))
}

/// Распаковывает `.tar.zst` из `archive` (склейка частей — вызывающий даёт один поток) в
/// `<root>/<game>`, пишет метку версии `version`. В архиве допускаются только пути под `<game>/`
/// (без `..`, абсолютных путей и ссылок). `on_file(файлов готово)` — ход.
///
/// # Errors
/// Архив битый или чужой (пути не под `<game>/`), диск — человеческим текстом.
pub fn unpack(
    archive: impl Read,
    root: &Path,
    game: &str,
    version: &str,
    cancel: &AtomicBool,
    on_file: &mut dyn FnMut(usize),
) -> Result<Unpacked, String> {
    replace_pack(root, game, version, |staging| {
        unpack_into(archive, staging, game, cancel, on_file)
    })
}

/// Общая транзакция для единого архива и набора независимых слоёв.
fn replace_pack(
    root: &Path,
    game: &str,
    version: &str,
    extract: impl FnOnce(&Path) -> Result<Unpacked, String>,
) -> Result<Unpacked, String> {
    if !matches!(game, "pc18" | "kdr" | "vz") {
        return Err("Неизвестная игра HD-пака".into());
    }
    let staging = staging_dir(root, game);
    remove_tree_tolerant(&staging);
    std::fs::create_dir_all(&staging).map_err(|error| super::net::disk_error(&staging, &error))?;
    let result = extract(&staging);
    let count = match result {
        Ok(Unpacked::Done(count)) => count,
        other => {
            remove_tree_tolerant(&staging);
            return other;
        }
    };
    let fresh = staging.join(game);
    if !fresh.is_dir() {
        remove_tree_tolerant(&staging);
        return Err(format!(
            "в архиве нет каталога «{game}/» — это пак другой игры"
        ));
    }
    let stamp = fresh.join(HD_VERSION_FILE);
    if let Err(error) = std::fs::write(&stamp, format!("{}\n", version.trim())) {
        remove_tree_tolerant(&staging);
        return Err(super::net::disk_error(&stamp, &error));
    }
    let target = root.join(game);
    let old = root.join(format!(".{game}.old"));
    remove_tree_tolerant(&old);
    if target.exists() {
        if let Err(error) = std::fs::rename(&target, &old) {
            remove_tree_tolerant(&staging);
            return Err(super::net::disk_error(&target, &error));
        }
    }
    if let Err(error) = std::fs::rename(&fresh, &target) {
        // Вернуть прежнюю версию на место.
        let _ = std::fs::rename(&old, &target);
        remove_tree_tolerant(&staging);
        return Err(super::net::disk_error(&target, &error));
    }
    remove_tree_tolerant(&old);
    remove_tree_tolerant(&staging);
    Ok(Unpacked::Done(count))
}

/// Каждый слой — целый tar.zst. Все объекты выбранной игры живут в её каталоге:
/// удаление/обновление одной установки не затрагивает остальные.
pub(super) fn unpack_layers(
    paths: &[PathBuf],
    root: &Path,
    game: &str,
    version: &str,
    cancel: &AtomicBool,
    on_file: &mut dyn FnMut(usize),
) -> Result<Unpacked, String> {
    use options::hd_map::{parse, MANIFEST};
    use std::collections::HashSet;
    replace_pack(root, game, version, |staging| {
        let dir = staging.join(game);
        std::fs::create_dir_all(dir.join("objects"))
            .map_err(|e| super::net::disk_error(&dir, &e))?;
        let mut files = HashSet::new();
        let broken = |e: std::io::Error| format!("ошибка чтения слоя HD ({e})");
        for path in paths {
            let input = File::open(path).map_err(|e| super::net::disk_error(path, &e))?;
            let decoder = zstd::stream::read::Decoder::new(input).map_err(broken)?;
            let mut tar = tar::Archive::new(decoder);
            for item in tar.entries().map_err(broken)? {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(Unpacked::Cancelled);
                }
                let mut entry = item.map_err(broken)?;
                let name = String::from_utf8(entry.path_bytes().into_owned())
                    .map_err(|_| "Неверное имя файла HD")?;
                let hash = name
                    .strip_prefix("objects/")
                    .and_then(|f| f.strip_suffix(".tga").or_else(|| f.strip_suffix(".mkv")));
                if !entry.header().entry_type().is_file()
                    || !(name == MANIFEST || hash.is_some_and(super::manifest::is_sha256))
                    || !files.insert(name.clone())
                {
                    return Err(format!("Недопустимый или повторный файл HD: {name}"));
                }
                let dest = dir.join(&name);
                let mut file =
                    File::create_new(&dest).map_err(|e| super::net::disk_error(&dest, &e))?;
                let mut hasher = Sha256::new();
                let mut buf = [0; 65536];
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(Unpacked::Cancelled);
                    }
                    let n = entry.read(&mut buf).map_err(broken)?;
                    if n == 0 {
                        break;
                    }
                    std::io::Write::write_all(&mut file, &buf[..n])
                        .map_err(|e| super::net::disk_error(&dest, &e))?;
                    hasher.update(&buf[..n]);
                }
                if let Some(expected) = hash {
                    let actual: String = hasher
                        .finalize()
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect();
                    if actual != expected {
                        return Err(format!("Повреждён объект HD: {name}"));
                    }
                }
                on_file(files.len());
            }
        }
        let text = std::fs::read_to_string(dir.join(MANIFEST)).map_err(broken)?;
        let mut rows = text.lines();
        if rows.next() != Some(format!("# {game}").as_str()) {
            return Err("Опись HD другой игры".into());
        }
        let mut names = HashSet::new();
        let mut objects = HashSet::new();
        for row in rows {
            let entry = parse(row).ok_or("Ошибка строки описи HD")?;
            if !names.insert(entry.logical) || !files.contains(&entry.object) {
                return Err(format!(
                    "Повтор имени или отсутствует объект HD: {}",
                    entry.original
                ));
            }
            objects.insert(entry.object);
        }
        if objects.is_empty() || objects.len() + 1 != files.len() {
            return Err("Состав слоёв HD не соответствует описи".into());
        }
        if cancel.load(Ordering::Relaxed) {
            return Ok(Unpacked::Cancelled);
        }
        Ok(Unpacked::Done(files.len()))
    })
}

fn unpack_into(
    archive: impl Read,
    staging: &Path,
    game: &str,
    cancel: &AtomicBool,
    on_file: &mut dyn FnMut(usize),
) -> Result<Unpacked, String> {
    let broken = |error: &dyn std::fmt::Display| format!("архив повреждён ({error})");
    let decoder = zstd::stream::read::Decoder::new(BufReader::new(archive))
        .map_err(|error| broken(&error))?;
    let mut tar = tar::Archive::new(decoder);
    tar.set_preserve_permissions(false);
    tar.set_preserve_mtime(true);
    tar.set_overwrite(true);
    let mut count = 0usize;
    for entry in tar.entries().map_err(|error| broken(&error))? {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Unpacked::Cancelled);
        }
        let mut entry = entry.map_err(|error| broken(&error))?;
        let path = entry.path().map_err(|error| broken(&error))?.into_owned();
        if !inside_game(&path, game) {
            return Err(format!(
                "в архиве чужой путь «{}» (ожидались только файлы под «{game}/»)",
                path.display()
            ));
        }
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            // Ссылки и прочее в HD-паке не нужны и не распаковываются.
            continue;
        }
        let done = entry
            .unpack_in(staging)
            .map_err(|error| super::net::disk_error(&staging.join(&path), &error))?;
        if !done {
            return Err(format!("в архиве недопустимый путь «{}»", path.display()));
        }
        if kind.is_file() {
            count += 1;
            on_file(count);
        }
    }
    Ok(Unpacked::Done(count))
}

/// Путь записи архива лежит под `<game>/` и не выходит наружу.
fn inside_game(path: &Path, game: &str) -> bool {
    let mut components = path
        .components()
        .filter(|c| !matches!(c, Component::CurDir));
    let first_ok = matches!(components.next(), Some(Component::Normal(name)) if name == game);
    first_ok && components.all(|c| matches!(c, Component::Normal(_)))
}

/// Пак, найденный на диске.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// Корень HD (`<игра>/kdrport_hd` или каталог в папке пользователя); файлы — в `<root>/<игра>`.
    pub root: PathBuf,
    /// Версия из метки; `None` — файлы положены вручную (окно их не удаляет).
    pub version: Option<String>,
    /// Сколько файлов (без метки версии).
    pub files: usize,
    /// Слой в папке пользователя (а не в каталоге игры).
    pub user_layer: bool,
}

/// Корни, где окно ищет пак установки: каталог игры (сильный слой) и папка пользователя.
#[must_use]
pub fn candidate_roots(game_root: &Path) -> Vec<(PathBuf, bool)> {
    let mut roots = vec![(game_root.join(options::paths::HD_SUBDIR), false)];
    if let Some(user) = options::paths::hd_user_dir(game_root) {
        roots.push((user, true));
    }
    roots
}

/// Паки игры `game` в корнях `roots` (`(корень, это папка пользователя)`); пустые каталоги не в счёт.
#[must_use]
pub fn find_installed(roots: &[(PathBuf, bool)], game: &str) -> Vec<Installed> {
    roots
        .iter()
        .filter_map(|(root, user_layer)| {
            let dir = root.join(game);
            let files = count_files(&dir);
            (files > 0).then(|| Installed {
                root: root.clone(),
                version: read_version(&dir),
                files,
                user_layer: *user_layer,
            })
        })
        .collect()
}

/// Метка версии в каталоге пака.
#[must_use]
pub fn read_version(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(HD_VERSION_FILE)).ok()?;
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

fn count_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => count_files(&path),
                Ok(kind) if kind.is_file() => usize::from(entry.file_name() != HD_VERSION_FILE),
                _ => 0,
            }
        })
        .sum()
}

/// Удаляет пак `game` из корня `root` (только поставленный окном — с меткой версии) и пустой корень.
///
/// # Errors
/// Пак без метки (положен вручную) или каталог не удалился.
pub fn remove(root: &Path, game: &str) -> Result<(), String> {
    let dir = root.join(game);
    if read_version(&dir).is_none() {
        return Err(format!(
            "{}: HD-файлы положены вручную, окно настроек их не удаляет",
            dir.display()
        ));
    }
    remove_tree_tolerant(&dir);
    if dir.exists() {
        return Err(format!("{}: не удалось удалить", dir.display()));
    }
    // Пустой корень (остался только он) — тоже убрать; чужие файлы рядом не трогаются.
    if std::fs::read_dir(root).is_ok_and(|mut entries| entries.next().is_none()) {
        let _ = std::fs::remove_dir(root);
    }
    Ok(())
}
