//! Справка по настройкам и флагам запуска: markdown в `docs/wiki/`, который строится из каталога
//! ([`crate::catalog`]) и данных справки ([`crate::help_data`]). Тест `wiki_files_are_in_sync` не даёт файлам
//! разойтись с кодом; обновить: `UPDATE_WIKI=1 cargo test -p options wiki_files_are_in_sync`.
use crate::catalog::{
    self, active_only_with, group_options, inactive_while, yolo_section, yolo_section_is_gated,
    Def, Group, Kind, Level, OptionDef, Origin, Status, LAUNCH_FLAGS, RETIRED_KEYS, YOLO_SECTIONS,
};
use crate::help_data::{help, IN_GAME_WINDOW_KEYS};
use crate::keymap;
use crate::paths::CONFIG_SUBDIR;
use std::fmt::Write as _;

/// Где лежит справка в сети: по ссылке `…/<страница>.md#<якорь>` открывается раздел ключа.
pub const WIKI_BASE_URL: &str = "https://github.com/petrpopov/kdr/blob/master/docs/wiki/";

/// Группы, у которых есть страница справки (все, у кого есть ключи).
pub const WIKI_GROUPS: [Group; 8] = [
    Group::Video,
    Group::Sound,
    Group::Input,
    Group::Gameplay,
    Group::Camera,
    Group::Interface,
    Group::Yolo,
    Group::Legacy,
];

/// Имя страницы группы (без `.md`).
#[must_use]
pub fn group_slug(group: Group) -> &'static str {
    match group {
        Group::Video => "video",
        Group::Sound => "sound",
        Group::Input => "input",
        Group::Gameplay => "gameplay",
        Group::Camera => "camera",
        Group::Interface => "interface",
        Group::Diagnostics => "diagnostics",
        Group::Yolo => "yolo",
        Group::Legacy => "legacy",
    }
}

/// Якорь раздела ключа по правилам GitHub: строчные буквы, точки и прочая пунктуация убираются, `_` и `-` остаются.
#[must_use]
pub fn help_anchor(key: &str) -> String {
    key.chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Страница справки ключа: `video.md`.
#[must_use]
pub fn help_page(key: &str) -> Option<String> {
    catalog::find(key).map(|def| format!("{}.md", group_slug(def.group)))
}

/// Ссылка на раздел справки ключа (для окна настроек): `https://github.com/petrpopov/kdr/blob/master/docs/wiki/video.md#portwindowwidth`.
#[must_use]
pub fn help_url(key: &str) -> Option<String> {
    help_page(key).map(|page| format!("{WIKI_BASE_URL}{page}#{}", help_anchor(key)))
}

/// Флаг командной строки игры.
#[derive(Clone, Copy, Debug)]
pub struct CliFlag {
    pub arg: &'static str,
    /// Что стоит после флага (пусто — флаг без значения).
    pub value: &'static str,
    /// Нужен ли он обычному игроку (иначе — для разработки и проверок).
    pub for_players: bool,
    pub text: &'static str,
}

/// Все флаги командной строки игры (`kdgame::core::cli`; тест игры `launch_flag_catalog_matches_cli` следит, что игра каждый узнаёт).
pub const CLI_FLAGS: &[CliFlag] = &[
    CliFlag { arg: "-nointro", value: "", for_players: true, text: "Не играть вступительные заставки при запуске." },
    CliFlag { arg: "-nofilms", value: "", for_players: true, text: "Не играть ролики вообще: ни заставки, ни ролик начала новой игры, ни ролики сценария. Видеотека «Ролики» в меню работает как обычно." },
    CliFlag { arg: "-fs", value: "", for_players: true, text: "На один запуск: полный экран без рамки (в режиме «Окно» — окно без рамки на весь рабочий стол). Перекрывает `port.window.mode`." },
    CliFlag { arg: "-windowed", value: "", for_players: true, text: "На один запуск: обычное окно. Перекрывает `port.window.mode`." },
    CliFlag { arg: "-nolog", value: "", for_players: true, text: "Не писать лог запуска в `kdrport_logs/`. То же делает `port.log.enabled = 0`." },
    CliFlag { arg: "-console", value: "", for_players: true, text: "На один запуск разрешить консоль на тильде без записи в настройки. Читерские команды консоли по-прежнему просят режим разработчика." },
    CliFlag { arg: "-level", value: "<имя уровня>", for_players: false, text: "Сразу войти в уровень, минуя главное меню (например `h_house`)." },
    CliFlag { arg: "-load", value: "<сохранение>", for_players: false, text: "Сразу загрузить сохранение, минуя главное меню." },
    CliFlag { arg: "-config", value: "<имя>", for_players: false, text: "Принимается, но пока ничего не меняет." },
    CliFlag { arg: "-notriggers", value: "", for_players: false, text: "Заменить сюжет пустым: ни триггеров, ни квестов, ни вступительных сцен. Уровень живёт без сценария." },
    CliFlag { arg: "-debugport", value: "<порт>", for_players: false, text: "Открыть отладочный порт `127.0.0.1:<порт>`: скрипт `tools/kdr_debug.py` спрашивает состояние живой игры, ставит паузу и делает шаги. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-sandbox", value: "", for_players: false, text: "Песочница: уровень на весь сеанс вне боя, бойца можно водить и стрелять без структуры ходов. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-possess-any", value: "", for_players: false, text: "Курсор выбирает любое тело, а не только отряд. Переключается клавишами Ctrl+P. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-autoturn", value: "", for_players: false, text: "Ход игрока завершается автоматически: ходят только стороны ИИ. Нужен для запуска без клавиатуры. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-freelook", value: "", for_players: false, text: "Мышь захватывается и вращает камеру; клавиша T переключает режим. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-path-preview", value: "", for_players: false, text: "Рисовать маршрут до клетки под курсором ещё до приказа. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-pose", value: "x,y,z,курс,наклон", for_players: false, text: "Поставить камеру уровня в точную позу (пять чисел, углы в градусах). Нужен, чтобы два кадра совпали точно. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-entry", value: "<1…8>", for_players: false, text: "Направить камеру уровня на точку перехода с этим номером. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-phase", value: "<число>", for_players: false, text: "Фаза кампании, в которой стартует уровень. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-give", value: "<имя предмета>", for_players: false, text: "Выдать этот предмет в руки каждому вооружённому телу уровня (имя из таблиц оружия, гранат, снаряжения). Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-seedanger", value: "<число>", for_players: false, text: "Закрепить «опасность» для музыки: сумму очков видимых врагов, по которой выбирается тема боя. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-rngseed", value: "<число>", for_players: false, text: "Посеять случайность известным числом, чтобы расстановка повторилась при следующем таком запуске." },
    CliFlag { arg: "-scenario", value: "<файл>", for_players: false, text: "Файл сценария для прогонщика без окна (`kdr-harness`). Обычная игра его не читает." },
    CliFlag { arg: "-headless", value: "", for_players: false, text: "Работать без окна. Ставит прогонщик; обычная игра флаг игнорирует." },
];

fn def_text(def: Def, kind: Kind) -> String {
    match (def, kind) {
        (Def::Int(v), Kind::Bool) => {
            if v == 0 {
                "выключено (0)".to_owned()
            } else {
                "включено (1)".to_owned()
            }
        }
        (Def::Int(v), Kind::Choice(items)) => usize::try_from(v)
            .ok()
            .and_then(|i| items.get(i))
            .map_or_else(|| v.to_string(), |name| format!("{v} — {name}")),
        (Def::Int(v), _) => v.to_string(),
        (Def::Float(v), _) => v.to_string(),
        (Def::Text(""), _) => "пусто".to_owned(),
        (Def::Text(v), _) => format!("«{v}»"),
    }
}

fn values_text(kind: Kind) -> String {
    match kind {
        Kind::Bool => "0 — выключено, 1 — включено".to_owned(),
        Kind::Int { min, max } if max == i64::MAX => format!("целое число, не меньше {min}"),
        Kind::Int { min, max } => format!("целое число от {min} до {max}"),
        Kind::Float { min, max } => format!("число от {min} до {max}"),
        Kind::Choice(items) => items
            .iter()
            .enumerate()
            .map(|(i, name)| format!("{i} — {name}"))
            .collect::<Vec<_>>()
            .join("; "),
        Kind::Text => "строка".to_owned(),
    }
}

/// Ссылка на раздел другого ключа (относительная, внутри `docs/wiki/`).
fn key_link(from_page: &str, key: &str) -> String {
    let page = help_page(key).unwrap_or_default();
    let target = if page == from_page {
        String::new()
    } else {
        page
    };
    format!("[`{key}`]({target}#{})", help_anchor(key))
}

fn render_key(out: &mut String, page: &str, def: &OptionDef) {
    let entry = help(def.key);
    let _ = writeln!(out, "### {}\n", def.key);
    let level = if def.level == Level::Advanced {
        " · редкая (видна при «Показать все опции»)"
    } else {
        ""
    };
    let _ = writeln!(out, "**{}**{level}\n", def.label);
    // Подробный текст справки заменяет короткую подсказку каталога; нет его — выводится подсказка.
    let text = entry
        .map(|e| e.details)
        .filter(|d| !d.is_empty())
        .unwrap_or(def.hint);
    let _ = writeln!(out, "{text}\n");
    let _ = writeln!(out, "- **Значения:** {}", values_text(def.kind));
    let _ = writeln!(out, "- **Умолчание:** {}", def_text(def.default, def.kind));
    if let Some(entry) = entry {
        let note = if entry.apply_note.is_empty() {
            String::new()
        } else {
            format!(". {}", entry.apply_note)
        };
        let _ = writeln!(
            out,
            "- **Когда подействует:** {}{note}",
            entry.apply.title()
        );
    }
    let mut where_to_change = vec![if crate::port_config::is_port_key(def.key) {
        "окно `kdrport-options` и файл `port.cfg` в папке настроек KDRPort (один на все игры)"
            .to_owned()
    } else {
        format!("окно `kdrport-options` и файл `{CONFIG_SUBDIR}/system.cfg` (у каждой игры свой)")
    }];
    if IN_GAME_WINDOW_KEYS.contains(&def.key) {
        where_to_change.push("внутриигровое окно настроек".to_owned());
    }
    if def.status != Status::Obsolete && !matches!(def.kind, Kind::Text) {
        where_to_change
            .push("консоль игры в режиме разработчика: `set <ключ> <значение>`".to_owned());
    }
    let _ = writeln!(out, "- **Где менять:** {}", where_to_change.join("; "));
    let original = match (def.origin, def.status) {
        (Origin::Port, _) => "нет, настройка добавлена портом",
        (Origin::Original, Status::Applied) => "да, ключ есть в оригинале, порт его применяет",
        (Origin::Original, Status::NotApplied) => {
            "да, ключ есть в оригинале, порт его пока не применяет"
        }
        (Origin::Original, Status::NoEffect) => {
            "да, ключ есть в оригинале, но там он ни на что не влияет"
        }
        (Origin::Original, Status::Obsolete) => "да, но устарел",
    };
    let _ = writeln!(out, "- **Есть в оригинале:** {original}");
    let mut related: Vec<String> = Vec::new();
    if def.group == Group::Yolo
        && def.key != "port.yolo.enabled"
        && yolo_section_is_gated(yolo_section(def.key))
    {
        related.push(format!(
            "работает только при включённом {}",
            key_link(page, "port.yolo.enabled")
        ));
    }
    if let Some((blocker, _)) = inactive_while(def.key) {
        related.push(format!(
            "недоступна, пока включён {}",
            key_link(page, blocker)
        ));
    }
    if let Some((owner, _)) = active_only_with(def.key) {
        related.push(format!(
            "доступна, только пока включён {}",
            key_link(page, owner)
        ));
    }
    if let Some(entry) = entry {
        for (other, how) in entry.related {
            related.push(format!("{}: {how}", key_link(page, other)));
        }
    }
    if !related.is_empty() {
        out.push_str("- **Связи:**\n");
        for line in related {
            let _ = writeln!(out, "  - {line}");
        }
    }
    out.push('\n');
}

fn render_group(group: Group) -> String {
    let page = format!("{}.md", group_slug(group));
    let mut out = String::new();
    let _ = writeln!(out, "# {}\n", group_title(group));
    let _ = writeln!(out, "[К оглавлению справки](README.md)\n");
    out.push_str(&format!("{}\n\n", group_intro(group)));
    let defs = group_options(group);
    if group == Group::Yolo {
        for section in YOLO_SECTIONS {
            let _ = writeln!(out, "## {section}\n");
            if yolo_section_is_gated(section) {
                let _ = writeln!(
                    out,
                    "Работает только при включённом {}.\n",
                    key_link(&page, "port.yolo.enabled")
                );
            }
            for def in defs.iter().filter(|d| yolo_section(d.key) == section) {
                render_key(&mut out, &page, def);
            }
        }
    } else {
        for def in defs {
            render_key(&mut out, &page, def);
        }
    }
    if group == Group::Input {
        out.push_str(&render_keys_section());
    }
    if group == Group::Legacy {
        out.push_str(&render_retired());
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

fn group_title(group: Group) -> String {
    match group {
        Group::Legacy => "Служебное и устаревшее".to_owned(),
        _ => group.title().to_owned(),
    }
}

fn group_intro(group: Group) -> &'static str {
    match group {
        Group::Video => "Окно, картинка, тени и освещение.",
        Group::Sound => "Громкости и музыка.",
        Group::Input => "Мышь и клавиши; список клавиш ниже.",
        Group::Gameplay => "Скорость, сложность и следы на карте.",
        Group::Camera => "За кем следит камера и как быстро едет.",
        Group::Interface => "Подсветки на карте и размер интерфейса.",
        Group::Yolo => "Всё, что порт добавил от себя: вид меню и загрузки, звук, журнал, консоль и «затеи». Затеи работают только при включённом `port.yolo.enabled`.",
        Group::Legacy => "Служебные ключи: обычно их не правят руками.",
        Group::Diagnostics => "",
    }
}

fn render_keys_section() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "## Клавиши\n");
    let _ = writeln!(
        out,
        "Клавиши меняются в окне `kdrport-options` на вкладке «Управление» и хранятся в файле `{}` в папке настроек KDRPort, одна раскладка на все игры. Игра перечитывает файл при загрузке карты. Не переназначаются `Esc`, Shift, Ctrl, Alt, Cmd и клавиши внутри окон игры (вопросы, ввод текста, сохранения).\n",
        keymap::FILE_NAME
    );
    out.push_str("| Действие | Название | Раздел | Умолчание | Откуда |\n|---|---|---|---|---|\n");
    for def in keymap::ACTIONS.iter().filter(|d| d.live) {
        let keys = def
            .default
            .iter()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(
            out,
            "| `{}{}` | {} | {} | {} | {} |",
            keymap::KEY_PREFIX,
            def.id,
            def.label,
            def.section.title(),
            keys,
            def.origin.title()
        );
    }
    out
}

fn render_retired() -> String {
    let mut out = String::from("## Снятые с поддержки ключи оригинала\n\n");
    out.push_str("Устаревшее железо 2000-х (DirectDraw/Direct3D 7, тройная буферизация, сжатие текстур, звуковой драйвер, сеть) и ключи, которых не читает даже оригинал. Порт их не использует: при чтении файла они игнорируются, при записи пропадают.\n\n");
    for key in RETIRED_KEYS {
        let _ = writeln!(out, "- `{key}`");
    }
    out
}

fn render_launch_flags() -> String {
    let mut out = String::new();
    out.push_str("# Флаги запуска\n\n[К оглавлению справки](README.md)\n\n");
    out.push_str("Флаги пишутся после имени программы: `kdrport -nointro -windowed`. Неизвестные флаги игнорируются. У оригинала флаги не работали, эти добавил порт.\n\n");
    out.push_str("## Окно запуска\n\n");
    let _ = writeln!(
        out,
        "Галки вкладки «Запуск» окна `kdrport-options` добавляют флаги к «Запуск игры». Выбор хранится в файле `launcher.cfg` в папке настроек KDRPort, один на все игры. Редкие галки видны при «Показать все опции»."
    );
    out.push_str("| Галка | Флаг | Что делает | Видна |\n|---|---|---|---|\n");
    for flag in LAUNCH_FLAGS {
        let _ = writeln!(
            out,
            "| {} | `{}` | {} | {} |",
            flag.label,
            flag.arg,
            flag.hint,
            if flag.level == Level::Basic {
                "всегда"
            } else {
                "редкая"
            }
        );
    }
    for (title, for_players) in [
        ("Флаги для игроков", true),
        ("Флаги для разработки и проверок", false),
    ] {
        let _ = writeln!(out, "\n## {title}\n");
        out.push_str("| Флаг | Значение | Что делает |\n|---|---|---|\n");
        for flag in CLI_FLAGS.iter().filter(|f| f.for_players == for_players) {
            let value = if flag.value.is_empty() {
                "—".to_owned()
            } else {
                format!("`{}`", flag.value)
            };
            let _ = writeln!(out, "| `{}` | {} | {} |", flag.arg, value, flag.text);
        }
    }
    out.push_str("\n## Режим разработчика\n\n");
    out.push_str("Любой отладочный флаг (`-pose`, `-entry`, `-phase`, `-possess-any`, `-give`, `-sandbox`, `-seedanger`, `-autoturn`, `-freelook`, `-path-preview`, `-debugport`) включает режим разработчика на этот запуск, что бы ни стояло в ");
    out.push_str(&key_link("launch-flags.md", "port.debug.enabled"));
    out.push_str(". Режим открывает читы и команды консоли.\n");
    out
}

fn render_readme() -> String {
    let mut out = String::new();
    out.push_str("# Справка по KDRPort\n\n");
    out.push_str("Что делает каждая настройка, какие у неё значения, когда правка подействует и с чем она связана. Страницы собраны из каталога настроек порта, поэтому не расходятся с игрой. Технические подробности по всем ключам — [`docs/options-keys.md`](../options-keys.md).\n\n");
    out.push_str("## Как устроены настройки\n\n");
    let _ = writeln!(
        out,
        "- Настройки игры (`system.*`, `game.*`) — в файле `{CONFIG_SUBDIR}/system.cfg` рядом с игрой, у каждой игры свои. Настройки порта (`port.*`), клавиши (`keys.cfg`) и флаги запуска (`launcher.cfg`) — одни на все игры, в папке настроек KDRPort (файл `port.cfg`). Меняются в окне `kdrport-options`, часть — во внутриигровом окне настроек; консоль игры (`set <ключ> <значение>`) — только в режиме разработчика."
    );
    out.push_str("- Правку, сделанную при запущенной игре, игра подхватывает сама. Когда подействует каждый ключ, сказано в его разделе.\n");
    out.push_str("- Ключи `port.*` добавил порт, остальные есть и в оригинале.\n");
    out.push_str("- Клавиши лежат в отдельном файле и описаны на странице «Управление».\n\n");
    out.push_str("## Настройки по группам\n\n");
    for group in WIKI_GROUPS {
        let defs = group_options(group);
        if defs.is_empty() {
            continue;
        }
        let _ = writeln!(
            out,
            "### [{}]({}.md)\n\n{}\n",
            group_title(group),
            group_slug(group),
            group_intro(group)
        );
        for def in defs {
            let _ = writeln!(
                out,
                "- [`{}`]({}.md#{}) — {}",
                def.key,
                group_slug(group),
                help_anchor(def.key),
                def.label
            );
        }
        out.push('\n');
    }
    out.push_str("## Флаги запуска\n\n");
    out.push_str(
        "[Флаги запуска](launch-flags.md): флаги командной строки игры и галки окна запуска.\n\n",
    );
    out.push_str(TUNING_SECTION);
    out
}

/// Раздел о файле параметров порта (`kdgame::core::tuning`): список параметров со справкой пишет сама игра (`tuning dump`).
const TUNING_SECTION: &str = "## Параметры порта\n\n\
- Файл `kdrport_tuning.toml` в папке настроек KDRPort (рядом с `port.cfg`) — числа самого порта, которых нет в данных игры: камера и обзор мышью, двойной щелчок, страховки хода компьютера, лимиты осколков и обломков, консоль, счётчик кадров. Константы оригинала и правила игры в нём не настраиваются.\n\
- Файла нет — всё по умолчанию; сам он не создаётся. Команда консоли `tuning dump` записывает шаблон со всеми параметрами, справкой, умолчанием и диапазоном; если файл уже есть, рядом появляется `kdrport_tuning.default.toml` с умолчаниями.\n\
- Формат TOML: раздел `[camera]`, строка `wheel_zoom_step = 3.0`. Перекрытие для одной игры — раздел `[game.<игра>.<раздел>]`, игра: `kdr` (ремастер), `vz` («Власть Закона»), `pc18` (доремастер).\n\
- Файл читается при запуске и при каждой загрузке уровня; `tuning reload` в консоли перечитывает сразу, `tuning` показывает отличия от умолчаний (они же пишутся строкой в лог). Неизвестный ключ и значение вне диапазона дают предупреждение в лог и не применяются.\n";

/// Все файлы справки: (имя файла в `docs/wiki/`, содержимое).
#[must_use]
pub fn render_wiki() -> Vec<(String, String)> {
    let mut files = vec![("README.md".to_owned(), render_readme())];
    for group in WIKI_GROUPS {
        if group_options(group).is_empty() {
            continue;
        }
        files.push((format!("{}.md", group_slug(group)), render_group(group)));
    }
    files.push(("launch-flags.md".to_owned(), render_launch_flags()));
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::OPTIONS;
    use crate::help_data::HELP;

    #[test]
    fn every_option_has_help() {
        for def in OPTIONS {
            assert!(help(def.key).is_some(), "{}: нет записи справки", def.key);
        }
        let keys: Vec<_> = HELP.iter().map(|e| e.key).collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(keys, sorted, "справка: ключи по алфавиту и без повторов");
        for entry in HELP {
            assert!(
                catalog::find(entry.key).is_some(),
                "{}: нет в каталоге",
                entry.key
            );
            for (other, how) in entry.related {
                assert!(
                    catalog::find(other).is_some(),
                    "{}: связь с {other}",
                    entry.key
                );
                assert!(!how.is_empty());
                assert_ne!(*other, entry.key);
            }
        }
        for key in IN_GAME_WINDOW_KEYS {
            assert!(catalog::find(key).is_some(), "{key}");
        }
    }

    #[test]
    fn every_group_with_keys_has_a_page() {
        for def in OPTIONS {
            assert!(
                WIKI_GROUPS.contains(&def.group),
                "{}: группа без страницы",
                def.key
            );
        }
    }

    #[test]
    fn anchors_follow_the_github_rules() {
        assert_eq!(help_anchor("port.window.width"), "portwindowwidth");
        assert_eq!(
            help_anchor("game.hidden_movement.enemy_related.move"),
            "gamehidden_movementenemy_relatedmove"
        );
        assert_eq!(
            help_url("port.window.width").as_deref(),
            Some("https://github.com/petrpopov/kdr/blob/master/docs/wiki/video.md#portwindowwidth")
        );
        assert_eq!(help_url("нет.такого"), None);
    }

    #[test]
    fn every_key_section_and_link_target_exists_in_the_files() {
        let files = render_wiki();
        for def in OPTIONS {
            let page = help_page(def.key).unwrap();
            let text = &files.iter().find(|(name, _)| *name == page).unwrap().1;
            assert!(
                text.contains(&format!("\n### {}\n", def.key)),
                "{}: нет раздела в {page}",
                def.key
            );
        }
    }

    /// Файлы `docs/wiki/*.md` — вывод [`render_wiki`]; лишних файлов в каталоге нет. Починка: `UPDATE_WIKI=1 cargo test -p options wiki_files_are_in_sync`.
    #[test]
    fn wiki_files_are_in_sync() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/wiki");
        let files = render_wiki();
        if std::env::var_os("UPDATE_WIKI").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                std::fs::remove_file(entry.path()).unwrap();
            }
            for (name, text) in &files {
                std::fs::write(dir.join(name), text).unwrap();
            }
        }
        for (name, text) in &files {
            let on_disk = std::fs::read_to_string(dir.join(name)).unwrap_or_default();
            assert_eq!(
                on_disk.replace("\r\n", "\n"),
                *text,
                "docs/wiki/{name} устарел: UPDATE_WIKI=1 cargo test -p options wiki_files_are_in_sync"
            );
        }
        let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        let mut expected: Vec<String> = files.iter().map(|(n, _)| n.clone()).collect();
        on_disk.sort();
        expected.sort();
        assert_eq!(
            on_disk, expected,
            "в docs/wiki лишние или недостающие файлы"
        );
    }

    #[test]
    fn cli_flags_are_unique_and_launch_flags_are_covered() {
        let mut args: Vec<_> = CLI_FLAGS.iter().map(|f| f.arg).collect();
        args.sort_unstable();
        let before = args.len();
        args.dedup();
        assert_eq!(before, args.len());
        for flag in LAUNCH_FLAGS {
            let name = flag.arg.split_whitespace().next().unwrap();
            assert!(
                CLI_FLAGS.iter().any(|f| f.arg == name),
                "{name}: нет в списке флагов командной строки"
            );
        }
    }
}
