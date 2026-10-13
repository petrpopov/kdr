//! Этап 6 (сцены, часть переводчика): реплики `scripts/ssphrases.txt` → `locale.txt` (раздел 5
//! спецификации) и условия запуска `scripts/sscenes/episode0..3.txt` → `pc18_sscenes.act`
//! (раздел 6). Тела сцен и проверки классов — ручной `kdrport_update/pc18/Scripts/acts/pc18_scenes.act`
//! (этап 7, не переводчик): он объявляет `condition pc18_guard_<класс>` и акт `pc18_scene_<класс>`,
//! на которые ссылаются триггеры отсюда.

use super::text::{cut_voice, is_ident, quest_ident, wav, Sheet};
use super::{LocaleRows, Log, PhaseConds, Reader};
use std::fmt::Write as _;

pub(super) const SSPHRASES: &str = "scripts/ssphrases.txt";

pub(super) fn episode_path(file: usize) -> String {
    format!("scripts/sscenes/episode{file}.txt")
}

/// Файлов таблиц сцен — по эпизоду, номер файла = эпизод `game.exe` с нуля {ПСК sub_5B2B50}.
const EPISODE_FILES: usize = 4;

pub(super) fn inputs() -> Vec<String> {
    std::iter::once(SSPHRASES.to_owned())
        .chain((0..EPISODE_FILES).map(episode_path))
        .collect()
}

/// Ключ реплики сцены: `episode1.scene6.troy` → `ss_e1_scene6_troy` (раздел 5): точки в ключе
/// нельзя — `say` принимает `.` разделителем аргументов (`parse.rs`, `dot_sep`).
#[must_use]
pub(super) fn ssphrase_key(name: &str) -> String {
    let name = name.trim();
    let rest = name
        .strip_prefix("episode")
        .map_or_else(|| name.to_owned(), |tail| format!("e{tail}"));
    format!("ss_{}", rest.replace('.', "_"))
}

/// `ssphrases.txt` → строки `locale.txt`. {ПСК sub_5AD260} колонка 0 — имя, колонка 1 — текст;
/// голос — разметка `$(…)`, как у сообщений заданий (`sub_5827A0`).
pub(super) fn ssphrases(read: &Reader<'_>, locale: &mut LocaleRows, log: &mut Log) {
    let Some(sheet) = super::sheet(read, SSPHRASES, log) else {
        return;
    };
    for row in &sheet.rows {
        let name = Sheet::cell(row, 0).trim();
        if name.is_empty() {
            continue;
        }
        let key = ssphrase_key(name);
        if !is_ident(&key) {
            log.note(
                SSPHRASES,
                format!("ключ {key:?} не годится для say, реплика выброшена"),
            );
            continue;
        }
        let (text, voice) = cut_voice(Sheet::cell(row, 1));
        locale.add(
            &key,
            &text,
            voice.as_deref().map(wav).as_deref(),
            log,
            SSPHRASES,
        );
    }
}

/// Фабрика `sub_5B25E0` {ПСК}: (эпизод файла, имя в таблице без регистра) → класс порта.
/// `Scene2/3/5` первого эпизода — мёртвый код (в таблицах нет), но фабрика их знает.
fn scene_class(file: usize, scene: &str) -> Option<&'static str> {
    let scene = scene.trim().to_ascii_lowercase();
    Some(match (file, scene.as_str()) {
        (0, "scene1") => "e1_scene1",
        (0, "scene2") => "e1_scene2",
        (0, "scene3") => "e1_scene3",
        (0, "scene4") => "e1_scene4",
        (0, "scene5") => "e1_scene5",
        (0, "scene6") => "e1_scene6",
        (0, "scene7a" | "scene7b") => "e1_scene7",
        (0, "finalvideo") => "e1_finalvideo",
        (1, "scene1") => "e2_scene1",
        (1, "scene2") => "e2_scene2",
        (1, "scene3") => "e2_scene3",
        (1, "finalvideo1" | "finalvideo2") => "e2_finalvideo",
        (2, "scene1") => "e3_scene1",
        (2, "scene2") => "e3_scene2",
        (2, "scene3") => "e3_scene3",
        (2, "scene4") => "e3_scene4",
        (2, "finalvideo") => "e3_finalvideo",
        (3, "scene1") => "e4_scene1",
        _ => return None,
    })
}

/// Маска фаз колонки `phase`: `sscanf("%d.%d.%d.%d")` {ПСК sub_5B2B50}; ничего не разобралось —
/// все четыре фазы; иначе фазы `0..4` из списка.
fn phase_mask(cell: &str) -> Vec<i64> {
    let mut found = Vec::new();
    let mut rest = cell;
    for index in 0..4 {
        if index > 0 {
            match rest.strip_prefix('.') {
                Some(tail) => rest = tail,
                None => break,
            }
        }
        let trimmed = rest.trim_start();
        let digits_from = usize::from(trimmed.starts_with(['-', '+']));
        let end = trimmed[digits_from..]
            .bytes()
            .position(|b| !b.is_ascii_digit())
            .map_or(trimmed.len(), |at| at + digits_from);
        if end == digits_from {
            break;
        }
        found.push(super::text::atoi(&trimmed[..end]));
        rest = &trimmed[end..];
    }
    if found.is_empty() {
        return vec![0, 1, 2, 3];
    }
    let mut phases: Vec<i64> = found.into_iter().filter(|p| (0..4).contains(p)).collect();
    phases.sort_unstable();
    phases.dedup();
    phases
}

/// `sscenes/episode0..3.txt` → `pc18_sscenes.act`. Колонки — по НОМЕРУ (заголовок не читается).
pub(super) fn sscenes(read: &Reader<'_>, phase_conds: &mut PhaseConds, log: &mut Log) -> Vec<u8> {
    let mut act = String::new();
    act.push_str(
        "// Переведено из scripts/sscenes/episode0..3.txt (kdrport, переводчик 1.8).\r\n\
         // Тела сцен и проверки классов (pc18_scene_*, pc18_guard_*) — ручной pc18_scenes.act.\r\n\r\n",
    );
    let mut emitted: Vec<(String, &'static str)> = Vec::new();
    for file in 0..EPISODE_FILES {
        let path = episode_path(file);
        let Some(sheet) = super::sheet(read, &path, log) else {
            continue;
        };
        for (index, row) in sheet.rows.iter().enumerate() {
            let scene = Sheet::cell(row, 0).trim();
            if scene.is_empty() {
                continue;
            }
            let Some(class) = scene_class(file, scene) else {
                log.note(
                    &path,
                    format!("сцена {scene:?} неизвестна фабрике sub_5B25E0, без триггера"),
                );
                continue;
            };
            // Тип — номер первой непустой колонки 1..5.
            let kind = (1..=5).find(|at| !Sheet::cell(row, *at).trim().is_empty());
            let object = Sheet::cell(row, 6).trim();
            let level = Sheet::cell(row, 7).trim();
            let to_level = Sheet::cell(row, 8).trim();
            let quest = Sheet::cell(row, 9).trim();
            let mask = phase_mask(Sheet::cell(row, 10));
            let names: Vec<&str> = [object, level, to_level]
                .into_iter()
                .filter(|name| !name.is_empty())
                .collect();
            if let Some(bad) = names.iter().find(|name| !is_ident(name)) {
                log.note(
                    &path,
                    format!("строка {index}: имя {bad:?} не годится для .act, без триггера"),
                );
                continue;
            }
            let phase = phase_conds.name(file, &mask);
            let context = |level: &str| (!level.is_empty()).then(|| format!("context({level})"));
            // Условие события. Строка таблицы — ОДНОРАЗОВАЯ: сыгранная сцена вычёркивает строку,
            // по которой запустилась {ДИЗ}: деструктор `ScriptScene` `sub_5B3990` при байте `+20`
            // (`0x5B3A2C cmp byte [edi+0x14],0`) зовёт `Eraser` сцены `+16` слотом 1
            // (`0x5B3A3B call [eax+4]`) = `sub_5B1F10` → `sub_5B2410`: строка текущего эпизода с тем
            // же типом и полями события удаляется из списка (vtable `ScriptSceneManager::Eraser`
            // `0x65E394`: слот 1 = `0x5B1F10`). Ctor каждой сцены ставит `+20 = 1` (`sub_5B49A0` и
            // др.); снимают его только старты, вернувшие 0 (проверка класса не прошла:
            // `sub_5B5AA0`, `sub_5B6550`, `sub_5B70E0`) — тогда строка остаётся и сыграет позже.
            // Порт: `strigger` с проверкой класса в условии — срабатывает один раз, когда событие и
            // проверка истинны вместе; ложная проверка его не тратит. Список перечитывается
            // только на смене эпизода (`sub_4F19A0` → `sub_5B2B50`) — у порта строки разных
            // эпизодов отделены условием эпизода/фазы.
            let event: Vec<String> = match kind {
                // 1 «загрузка уровня».
                Some(1) => context(level).into_iter().chain([phase.clone()]).collect(),
                // 2 «уход L → T»: точного события у порта нет (`on_leave_level` не знает цели).
                // До решения владельца — после входа в T нового эпизода, один раз (раздел 6.5).
                Some(2) => {
                    if to_level.is_empty() {
                        log.note(
                            &path,
                            format!("строка {index}: уход без целевого уровня, без триггера"),
                        );
                        continue;
                    }
                    if mask != [0, 1, 2, 3] {
                        log.note(
                            &path,
                            format!("строка {index}: маска фаз ухода не переносится"),
                        );
                    }
                    vec![
                        format!("context({to_level})"),
                        format!("episode({})", file + 1),
                    ]
                }
                Some(3) => std::iter::once(format!("on_dead({object})"))
                    .chain(context(level))
                    .chain([phase.clone()])
                    .collect(),
                Some(4) => context(level)
                    .into_iter()
                    .chain([format!("on_talk({object})"), phase.clone()])
                    .collect(),
                // 5 «задание закончено»: у порта нет импульса конца задания, есть состояние.
                Some(5) => {
                    let quest = quest_ident(quest);
                    if !is_ident(&quest) {
                        log.note(
                            &path,
                            format!("строка {index}: задание {quest:?} не годится, без триггера"),
                        );
                        continue;
                    }
                    std::iter::once(format!("passed({quest})"))
                        .chain(context(level))
                        .chain([phase.clone()])
                        .collect()
                }
                _ => {
                    log.note(&path, format!("строка {index} ({scene}): тип события не задан — у game.exe сцена не запустится никогда"));
                    continue;
                }
            };
            let condition = event.join(" & ");
            if emitted.iter().any(|(c, k)| *c == condition && *k == class) {
                log.note(
                    &path,
                    format!(
                        "строка {index} ({scene}): то же условие и класс уже есть — не повторяется"
                    ),
                );
                continue;
            }
            emitted.push((condition.clone(), class));
            let _ = write!(
                act,
                "// {path}: {scene}\r\nstrigger pc18_ss_e{file}_{index} = {condition} & pc18_guard_{class} : pc18_scene_{class}.\r\n"
            );
        }
    }
    super::text::encode(&act)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssphrase_keys_lose_their_dots() {
        assert_eq!(ssphrase_key("episode1.scene6.troy"), "ss_e1_scene6_troy");
        assert_eq!(ssphrase_key("episode4.scene1.roby"), "ss_e4_scene1_roby");
    }

    #[test]
    fn the_phase_mask_uses_dots_and_empty_means_all() {
        assert_eq!(phase_mask(""), vec![0, 1, 2, 3]);
        assert_eq!(phase_mask("0.2"), vec![0, 2]);
        assert_eq!(phase_mask("1"), vec![1]);
        assert_eq!(phase_mask("5"), Vec::<i64>::new());
    }

    #[test]
    fn the_factory_ignores_case_and_folds_scene7() {
        assert_eq!(scene_class(0, "Scene7B"), Some("e1_scene7"));
        assert_eq!(scene_class(1, "finalvideo2"), Some("e2_finalvideo"));
        assert_eq!(scene_class(3, "scene2"), None);
    }
}
