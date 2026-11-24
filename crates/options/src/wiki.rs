//! Справка по настройкам и флагам запуска: markdown в `docs/wiki/`, который строится из каталога
//! ([`crate::catalog`]) и данных справки ([`crate::help_data`]). Тест `wiki_files_are_in_sync` не даёт файлам
//! разойтись с кодом; обновить: `UPDATE_WIKI=1 cargo test -p options wiki_files_are_in_sync`.
//! Страницы «Начало» и «HD-ресурсы» ([`START_PAGES`], [`HD_PAGES`]) пишутся руками: генератор их не
//! трогает, только ставит ссылки в оглавление. Разделы `## …` оглавления — группы меню вики на сайте.
use crate::catalog::{
    self, group_options, section, sections, Def, Group, Kind, Level, OptionDef, Origin,
    LAUNCH_FLAGS,
};
use crate::help_data::{help, Apply};
use crate::keymap;
use crate::paths::CONFIG_SUBDIR;
use std::fmt::Write as _;

/// Где лежит справка в сети: по ссылке `…/<страница>.md#<якорь>` открывается строка ключа в таблице.
pub const WIKI_BASE_URL: &str = "https://github.com/petrpopov/kdr/blob/master/docs/wiki/";

/// Группы, у которых есть страница справки (служебные ключи `Legacy` в справку не попадают).
pub const WIKI_GROUPS: [Group; 8] = [
    Group::Video,
    Group::Sound,
    Group::Input,
    Group::Gameplay,
    Group::Camera,
    Group::Interface,
    Group::Yolo,
    Group::Debug,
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
        Group::Debug => "debug",
        Group::Yolo => "yolo",
        Group::Legacy => "legacy",
    }
}

/// Якорь строки ключа в таблице страницы ([`anchor_tag`]): строчные буквы, точки и прочая пунктуация
/// убираются, `_` и `-` остаются — как якорь GitHub у прежних заголовков `### <ключ>`, так что старые ссылки живы.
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
    catalog::find(key)
        .filter(|def| WIKI_GROUPS.contains(&def.group))
        .map(|def| format!("{}.md", group_slug(def.group)))
}

/// Ссылка на строку ключа в справке (для окна настроек): `https://github.com/petrpopov/kdr/blob/master/docs/wiki/video.md#portwindowwidth`.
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
    CliFlag { arg: "-sandbox", value: "", for_players: false, text: "Песочница: уровень на весь сеанс вне боя, персонажа можно водить и стрелять без структуры ходов. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-possess-any", value: "", for_players: false, text: "Курсор выбирает любое тело, а не только отряд. Переключается клавишами Ctrl+P. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-autoturn", value: "", for_players: false, text: "Ход игрока завершается автоматически: ходят только стороны ИИ. Нужен для запуска без клавиатуры. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-freelook", value: "", for_players: false, text: "Мышь захватывается и вращает камеру; клавиша T переключает режим. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-path-preview", value: "", for_players: false, text: "Рисовать маршрут до хекса под курсором ещё до приказа. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-pose", value: "x,y,z,курс,наклон", for_players: false, text: "Поставить камеру уровня в точную позу (пять чисел, углы в градусах). Нужен, чтобы два кадра совпали точно. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-entry", value: "<1…8>", for_players: false, text: "Направить камеру уровня на точку перехода с этим номером. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-phase", value: "<число>", for_players: false, text: "Фаза кампании, в которой стартует уровень. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-give", value: "<имя предмета>", for_players: false, text: "Выдать этот предмет в руки каждому вооружённому телу уровня (имя из таблиц оружия, гранат, снаряжения). Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-seedanger", value: "<число>", for_players: false, text: "Закрепить «опасность» для музыки: сумму очков видимых врагов, по которой выбирается тема боя. Включает режим разработчика на этот запуск." },
    CliFlag { arg: "-rngseed", value: "<число>", for_players: false, text: "Посеять случайность известным числом, чтобы расстановка повторилась при следующем таком запуске." },
    CliFlag { arg: "-scenario", value: "<файл>", for_players: false, text: "Файл сценария для прогонщика без окна (`kdr-harness`). Обычная игра его не читает." },
    CliFlag { arg: "-headless", value: "", for_players: false, text: "Работать без окна. Ставит прогонщик; обычная игра флаг игнорирует." },
];

/// Значок опции, которую добавил порт (у оригинала её нет), на обычных вкладках окна и в справке.
pub const PORT_MARK: &str = "★";

/// Помечать ли опцию значком порта: любой ключ порта, кроме вкладки YOLO (там порта всё и это сказано
/// заголовком) и служебных.
#[must_use]
pub fn is_port_marked(def: &OptionDef) -> bool {
    def.origin == Origin::Port && !matches!(def.group, Group::Yolo | Group::Legacy)
}

/// Знак строки таблицы: настройке нужен перезапуск игры.
pub const RESTART_MARK: &str = "↻";

/// Шапка таблицы настроек на страницах групп.
const TABLE_HEAD: &str =
    "| Настройка | Что делает | Значения | По умолчанию | ↻ |\n|---|---|---|---|---|\n";

fn def_text(def: Def, kind: Kind) -> String {
    match (def, kind) {
        (Def::Int(v), Kind::Bool) => if v == 0 { "выкл" } else { "вкл" }.to_owned(),
        (Def::Int(v), Kind::Choice(items)) => usize::try_from(v)
            .ok()
            .and_then(|i| items.get(i))
            .map_or_else(|| v.to_string(), |name| (*name).to_owned()),
        (Def::Int(v), _) => v.to_string(),
        (Def::Float(v), _) => v.to_string(),
        (Def::Text(""), _) => "пусто".to_owned(),
        (Def::Text(v), _) => format!("«{v}»"),
    }
}

/// Значения коротко. Целое с умолчанием вне диапазона (`0` у ширины окна — «по экрану») показывает его
/// отдельно: `0 · 800–7680`.
fn values_text(kind: Kind, default: Def) -> String {
    let below = match (kind, default) {
        (Kind::Int { min, .. }, Def::Int(v)) if v < min => format!("{v} · "),
        _ => String::new(),
    };
    match kind {
        Kind::Bool => "вкл / выкл".to_owned(),
        Kind::Int { min, max } if max == i64::MAX => format!("{below}от {min}"),
        Kind::Int { min, max } => format!("{below}{min}–{max}"),
        Kind::Float { min, max } => format!("{min}–{max}"),
        Kind::Choice(items) => items.join(" · "),
        Kind::Text => "строка".to_owned(),
    }
}

/// Текст для ячейки таблицы: `|` экранируется, переводы строк — пробелы.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// Якорь строки ключа в таблице: `<a id="portwindowwidth"></a>`. GitHub ставит id с приставкой
/// `user-content-` и сам переходит по `#portwindowwidth`, так что ссылки вида `video.md#portwindowwidth`
/// ([`help_url`], оглавление, ссылки между страницами) ведут на строку.
#[must_use]
pub fn anchor_tag(key: &str) -> String {
    format!("<a id=\"{}\"></a>", help_anchor(key))
}

/// Ссылка на строку другого ключа (относительная, внутри `docs/wiki/`).
fn key_link(from_page: &str, key: &str) -> String {
    let page = help_page(key).unwrap_or_default();
    let target = if page == from_page {
        String::new()
    } else {
        page
    };
    format!("[`{key}`]({target}#{})", help_anchor(key))
}

/// Строка таблицы ключа: название (★ у опций порта) с якорем и ключом, описание, значения, умолчание, ↻.
fn render_row(out: &mut String, def: &OptionDef) {
    let entry = help(def.key);
    let mark = if is_port_marked(def) {
        format!(" {PORT_MARK}")
    } else {
        String::new()
    };
    // Текст справки заменяет короткую подсказку каталога; нет его — выводится подсказка.
    let text = entry
        .map(|e| e.details)
        .filter(|d| !d.is_empty())
        .unwrap_or(def.hint);
    let restart = entry.is_some_and(|e| e.apply == Apply::Restart);
    let _ = writeln!(
        out,
        "| {}**{}**{mark}<br>`{}` | {} | {} | {} | {} |",
        anchor_tag(def.key),
        cell(def.label),
        def.key,
        cell(text),
        cell(&values_text(def.kind, def.default)),
        cell(&def_text(def.default, def.kind)),
        if restart { RESTART_MARK } else { "" }
    );
}

/// Строка-легенда над первой таблицей: только знаки, которые есть на странице.
fn legend(defs: &[&OptionDef]) -> Option<String> {
    let mut parts = Vec::new();
    if defs.iter().any(|def| is_port_marked(def)) {
        parts.push(format!("{PORT_MARK} — добавлено портом"));
    }
    if defs
        .iter()
        .any(|def| help(def.key).is_some_and(|e| e.apply == Apply::Restart))
    {
        parts.push(format!("{RESTART_MARK} — нужен перезапуск игры"));
    }
    (!parts.is_empty()).then(|| format!("{}.", parts.join(", ")))
}

fn render_group(group: Group) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# {}\n", group_title(group));
    let _ = writeln!(out, "[К оглавлению справки](README.md)\n");
    out.push_str(&format!("{}\n\n", group_intro(group)));
    let defs = group_options(group);
    if let Some(line) = legend(&defs) {
        let _ = writeln!(out, "{line}\n");
    }
    for name in sections(group) {
        let rows: Vec<_> = defs.iter().filter(|d| section(d.key) == *name).collect();
        if rows.is_empty() {
            continue;
        }
        if !name.is_empty() {
            let _ = writeln!(out, "## {name}\n");
        }
        out.push_str(TABLE_HEAD);
        for def in rows {
            render_row(&mut out, def);
        }
        out.push('\n');
    }
    if group == Group::Input {
        out.push_str(&render_keys_section());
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
        Group::Sound => "Громкости, музыка и реплики.",
        Group::Input => "Мышь и клавиши; список клавиш ниже.",
        Group::Gameplay => "Сложность, скорость, автосейвы и удобства.",
        Group::Camera => "За кем следит камера и как быстро едет.",
        Group::Interface => "Подсветки и надписи на карте, размер интерфейса, вид меню и загрузки.",
        Group::Yolo => "Затеи порта, которые меняют механику и игровой процесс. Работают только при включённом `port.yolo.enabled`.",
        Group::Debug => "Режим разработчика, журнал, консоль и отладочный порт.",
        Group::Legacy => "Служебные ключи: обычно их не правят руками.",
    }
}

fn render_keys_section() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "## Клавиши\n");
    let _ = writeln!(
        out,
        "Клавиши меняются на вкладке «Управление» окна `kdrport-options`. Esc, Shift, Ctrl и Alt не переназначаются.\n"
    );
    out.push_str("| Раздел | Действие | Клавиши |\n|---|---|---|\n");
    for def in keymap::ACTIONS.iter().filter(|d| d.live && !d.advanced) {
        let keys = def
            .default
            .iter()
            .map(|k| format!("`{}`", keymap::action_key_title(def, k, false)))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(
            out,
            "| {} | {} | {} |",
            def.section.title(),
            def.label,
            keys
        );
    }
    out
}

fn render_launch_flags() -> String {
    let mut out = String::new();
    out.push_str("# Флаги запуска\n\n[К оглавлению справки](README.md)\n\n");
    out.push_str("Флаги пишутся после имени программы: `kdrport -nointro -windowed`. Неизвестные флаги игнорируются.\n\n");
    out.push_str("## Окно запуска\n\n");
    let _ = writeln!(
        out,
        "Галки вкладки «Запуск» окна `kdrport-options` добавляют флаги к «Запуск игры».\n"
    );
    out.push_str("| Галка | Флаг | Что делает |\n|---|---|---|\n");
    for flag in LAUNCH_FLAGS.iter().filter(|f| f.level == Level::Basic) {
        let _ = writeln!(out, "| {} | `{}` | {} |", flag.label, flag.arg, flag.hint);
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
    out.push_str(
        "Любой отладочный флаг включает режим разработчика на этот запуск, что бы ни стояло в ",
    );
    out.push_str(&key_link("launch-flags.md", "port.debug.enabled"));
    out.push_str(".\n");
    out
}

/// Страница справки, которую пишут руками, а не строят из каталога: файл в `docs/wiki/`,
/// заголовок и строка для оглавления. Генератор их не трогает, только ссылается из README.
#[derive(Clone, Copy, Debug)]
pub struct ManualPage {
    pub file: &'static str,
    pub title: &'static str,
    pub intro: &'static str,
}

/// Раздел «Начало»: первый запуск и частые вопросы.
pub const START_PAGES: &[ManualPage] = &[
    ManualPage {
        file: "getting-started.md",
        title: "Первый запуск",
        intro: "Где порт ищет игру, установщик без Windows, несколько игр, где лежат настройки и сейвы.",
    },
    ManualPage {
        file: "faq.md",
        title: "Частые вопросы",
        intro: "Игра не находится, нет звука или роликов, чёрный экран, как вернуть всё как в оригинале.",
    },
];

/// Раздел «HD-ресурсы».
pub const HD_PAGES: &[ManualPage] = &[ManualPage {
    file: "hd-resources.md",
    title: "HD-ресурсы",
    intro: "Интерфейс в 4× и ролики в 2×: загрузка во вкладке «HD-ресурсы» окна настроек.",
}];

/// Все страницы, которые пишутся руками.
pub fn manual_pages() -> impl Iterator<Item = &'static ManualPage> {
    START_PAGES.iter().chain(HD_PAGES)
}

fn render_manual_links(out: &mut String, pages: &[ManualPage]) {
    for page in pages {
        let _ = writeln!(
            out,
            "### [{}]({})\n\n{}\n",
            page.title, page.file, page.intro
        );
    }
}

/// Оглавление справки. Разделы второго уровня (`## Начало`, `## Настройки`, `## HD-ресурсы`) —
/// группы бокового меню вики на сайте, ссылки `### [Название](файл.md)` — её страницы.
fn render_readme() -> String {
    let mut out = String::new();
    out.push_str("# Справка по KDRPort\n\n");
    out.push_str("Первый запуск, что делает каждая настройка, флаги запуска и HD-ресурсы.\n\n");
    out.push_str("## Начало\n\n");
    render_manual_links(&mut out, START_PAGES);
    out.push_str("## Настройки\n\n");
    out.push_str("Что делает каждая настройка и какие у неё значения. Где они хранятся:\n\n");
    let _ = writeln!(
        out,
        "- `system.*`, `game.*` — файл `{CONFIG_SUBDIR}/system.cfg` рядом с игрой, у каждой игры свой.\n- `port.*`, клавиши и флаги запуска — папка настроек KDRPort (`port.cfg`, `keys.cfg`, `launcher.cfg`), одна на все игры.\n"
    );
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
    out.push_str("### [Флаги запуска](launch-flags.md)\n\n");
    out.push_str("Флаги командной строки игры и галки окна запуска.\n\n");
    out.push_str("## HD-ресурсы\n\n");
    render_manual_links(&mut out, HD_PAGES);
    out.push_str(TUNING_SECTION);
    out
}

/// Раздел о файле параметров порта (`kdgame::core::tuning`): список параметров со справкой пишет сама игра (`tuning dump`).
const TUNING_SECTION: &str = "## Файл параметров\n\n\
`kdrport_tuning.toml` в папке настроек KDRPort: камера, двойной щелчок, лимиты осколков и прочие числа. Файла нет — всё по умолчанию. Команда консоли `tuning dump` записывает шаблон со всеми параметрами, `tuning reload` перечитывает файл.\n";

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
    // В русской справке используем короткое тире; отдельное тире в пустой
    // ячейке таблицы (например, флаг без значения) оставляем как знак пропуска.
    for (_, body) in &mut files {
        *body = body.replace(" — ", " – ").replace("| – |", "| — |");
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::OPTIONS;
    use crate::help_data::{HELP, IN_GAME_WINDOW_KEYS};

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
        }
        for key in IN_GAME_WINDOW_KEYS {
            assert!(catalog::find(key).is_some(), "{key}");
        }
    }

    #[test]
    fn every_group_with_keys_has_a_page() {
        for def in OPTIONS.iter().filter(|d| d.group != Group::Legacy) {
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
        assert_eq!(
            anchor_tag("port.window.width"),
            "<a id=\"portwindowwidth\"></a>"
        );
    }

    /// Якорь заголовка по правилам GitHub: строчные, пробелы — `-`, прочая пунктуация (кроме `_` и `-`) убирается.
    fn heading_anchor(text: &str) -> String {
        text.trim()
            .chars()
            .filter_map(|c| match c {
                ' ' => Some('-'),
                c if c.is_alphanumeric() || c == '_' || c == '-' => Some(c),
                _ => None,
            })
            .flat_map(char::to_lowercase)
            .collect()
    }

    /// Все якоря страницы: заголовки `##`/`###` и `<a id="…">` строк таблиц.
    fn page_anchors(body: &str) -> Vec<String> {
        let mut out: Vec<String> = body
            .lines()
            .filter_map(|l| l.strip_prefix("### ").or_else(|| l.strip_prefix("## ")))
            .map(heading_anchor)
            .collect();
        for (at, _) in body.match_indices("<a id=\"") {
            let rest = &body[at + 7..];
            out.push(rest[..rest.find('"').unwrap()].to_owned());
        }
        out
    }

    /// Ссылки `](файл.md#якорь)` и `](#якорь)` текста ведут на существующие файлы и якоря.
    fn check_links(name: &str, text: &str, files: &[(String, String)], dir: &std::path::Path) {
        for (at, _) in text.match_indices("](") {
            let target = &text[at + 2..];
            let target = &target[..target.find(')').unwrap()];
            if target.starts_with("http") || !(target.contains(".md") || target.starts_with('#')) {
                continue;
            }
            let (file, anchor) = target.split_once('#').unwrap_or((target, ""));
            let file = if file.is_empty() { name } else { file };
            let body = files
                .iter()
                .find(|(n, _)| n == file)
                .map(|(_, body)| body.clone())
                .or_else(|| std::fs::read_to_string(dir.join(file)).ok())
                .unwrap_or_else(|| panic!("{name}: ссылка на несуществующий {file}"));
            if !anchor.is_empty() {
                assert!(
                    page_anchors(&body).iter().any(|a| a == anchor),
                    "{name}: нет якоря #{anchor} в {file}"
                );
            }
        }
    }

    /// У каждого ключа на своей странице — ровно одна строка таблицы с якорем [`help_anchor`]
    /// (туда ведёт [`help_url`]), названием и ключом; якоря страницы не повторяются.
    #[test]
    fn every_key_has_a_row_with_its_anchor() {
        let files = render_wiki();
        for def in OPTIONS {
            let Some(page) = help_page(def.key) else {
                assert_eq!(def.group, Group::Legacy, "{}: нет страницы", def.key);
                continue;
            };
            let text = &files.iter().find(|(name, _)| *name == page).unwrap().1;
            let rows: Vec<_> = text
                .lines()
                .filter(|l| l.starts_with(&format!("| {}**", anchor_tag(def.key))))
                .collect();
            assert_eq!(rows.len(), 1, "{}: нет строки с якорем в {page}", def.key);
            assert!(
                rows[0].contains(&format!("**{}**", def.label))
                    && rows[0].contains(&format!("<br>`{}` |", def.key)),
                "{}: в строке нет названия или ключа: {}",
                def.key,
                rows[0]
            );
            assert_eq!(rows[0].matches(" | ").count(), 4, "{}: пять ячеек", def.key);
            let url = help_url(def.key).unwrap();
            assert!(url.ends_with(&format!("{page}#{}", help_anchor(def.key))));
        }
        for (name, text) in &files {
            let mut anchors = page_anchors(text);
            let all = anchors.len();
            anchors.sort();
            anchors.dedup();
            assert_eq!(all, anchors.len(), "{name}: якоря повторяются");
        }
    }

    /// Ссылки сгенерированных страниц (оглавление, флаги запуска, тексты справки) ведут на существующие якоря.
    #[test]
    fn generated_links_point_to_existing_anchors() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/wiki");
        let files = render_wiki();
        for (name, text) in &files {
            check_links(name, text, &files, &dir);
        }
    }

    /// Файлы `docs/wiki/*.md` — вывод [`render_wiki`]; лишних файлов в каталоге нет. Починка: `UPDATE_WIKI=1 cargo test -p options wiki_files_are_in_sync`.
    #[test]
    fn wiki_files_are_in_sync() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/wiki");
        let files = render_wiki();
        let manual: Vec<&str> = manual_pages().map(|page| page.file).collect();
        if std::env::var_os("UPDATE_WIKI").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !manual.contains(&name.as_str()) {
                    std::fs::remove_file(entry.path()).unwrap();
                }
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
        expected.extend(manual.iter().map(|n| (*n).to_owned()));
        on_disk.sort();
        expected.sort();
        assert_eq!(
            on_disk, expected,
            "в docs/wiki лишние или недостающие файлы"
        );
    }

    /// Страницы, которые пишутся руками: заголовок как в оглавлении, ссылка на оглавление,
    /// ссылки на соседние страницы ведут на существующие файлы и разделы ключей.
    #[test]
    fn manual_pages_match_the_readme_and_link_to_real_sections() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/wiki");
        let files = render_wiki();
        let readme = &files[0].1;
        for page in manual_pages() {
            let text = std::fs::read_to_string(dir.join(page.file))
                .unwrap_or_else(|_| panic!("нет docs/wiki/{}", page.file))
                .replace("\r\n", "\n");
            assert!(
                text.starts_with(&format!(
                    "# {}\n\n[К оглавлению справки](README.md)\n",
                    page.title
                )),
                "{}: первая строка — «# {}», затем ссылка на оглавление",
                page.file,
                page.title
            );
            assert!(readme.contains(&format!("### [{}]({})", page.title, page.file)));
            check_links(page.file, &text, &files, &dir);
        }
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
