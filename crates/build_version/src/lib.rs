//! Помощник сборочных скриптов программ порта (`kdrport`, `kdrport-options`, `startup`): какой коммит собран и с метки ли выпуска.
//!
//! Скрипт программы зовёт [`emit`], а программа на старте — `options::init_build_version!()`; строку версии собирает
//! `options::links::version` (одно место для игры, окна настроек и окна запуска). Добавка порта.
//!
//! Сведения пишутся только в конечные программы, а не в общий крейт `options`: иначе каждый коммит пересобирал бы движок.
//!
//! Откуда берётся:
//! * метка выпуска — `KDRPORT_RELEASE_TAG`, иначе `CI_COMMIT_TAG` (Woodpecker ставит её на сборке по метке), иначе
//!   `git describe --tags --exact-match --match v*`; берётся только метка вида `v*`;
//! * коммит — `KDRPORT_COMMIT`, иначе `CI_COMMIT_SHA` (Woodpecker), иначе `git rev-parse HEAD`; первые 7 знаков.
//!
//! Нет git и нет переменных (сборка из архива исходников) — оба значения пустые, сборка не падает.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Переменная окружения сборки с коротким коммитом (пустая — коммит неизвестен).
pub const COMMIT_VAR: &str = "KDRPORT_COMMIT_SHORT";
/// Переменная окружения сборки с меткой выпуска `v*` (пустая — сборка не с метки).
pub const TAG_VAR: &str = "KDRPORT_RELEASE_TAG";

/// Длина короткого коммита.
const SHORT: usize = 7;

/// Вывести для cargo `rustc-env` с коммитом и меткой и условия перезапуска скрипта.
pub fn emit() {
    for var in [
        "KDRPORT_RELEASE_TAG",
        "CI_COMMIT_TAG",
        "KDRPORT_COMMIT",
        "CI_COMMIT_SHA",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()));
    for path in git_watch_paths(&dir) {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let tag = release_tag(&dir).unwrap_or_default();
    let commit = commit(&dir).unwrap_or_default();
    println!("cargo:rustc-env={TAG_VAR}={tag}");
    println!("cargo:rustc-env={COMMIT_VAR}={commit}");
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Метка выпуска `v*`, если сборка с неё.
fn release_tag(dir: &Path) -> Option<String> {
    env_nonempty("KDRPORT_RELEASE_TAG")
        .or_else(|| env_nonempty("CI_COMMIT_TAG"))
        .or_else(|| {
            git(
                dir,
                &[
                    "describe",
                    "--tags",
                    "--exact-match",
                    "--match",
                    "v*",
                    "HEAD",
                ],
            )
        })
        .filter(|tag| tag.starts_with('v'))
}

/// Короткий коммит сборки.
fn commit(dir: &Path) -> Option<String> {
    let full = env_nonempty("KDRPORT_COMMIT")
        .or_else(|| env_nonempty("CI_COMMIT_SHA"))
        .or_else(|| git(dir, &["rev-parse", "HEAD"]))?;
    let short: String = full.chars().take(SHORT).collect();
    short
        .chars()
        .all(|ch| ch.is_ascii_hexdigit())
        .then_some(short)
}

/// Файлы git, смена которых меняет коммит или метки: `HEAD` рабочей копии, ветки, метки, `packed-refs`.
fn git_watch_paths(dir: &Path) -> Vec<PathBuf> {
    let resolve = |arg: &str| git(dir, &["rev-parse", arg]).map(|path| dir.join(path));
    let mut paths = Vec::new();
    if let Some(git_dir) = resolve("--git-dir") {
        paths.push(git_dir.join("HEAD"));
    }
    if let Some(common) = resolve("--git-common-dir") {
        paths.push(common.join("packed-refs"));
        paths.push(common.join("refs/heads"));
        paths.push(common.join("refs/tags"));
    }
    paths.retain(|path| path.exists());
    paths
}
