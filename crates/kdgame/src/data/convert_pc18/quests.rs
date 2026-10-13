//! Этап 6 (задания): `scripts/quests/quests_1..4.txt` → `pc18_quests_N.act` + тексты в
//! `locale.txt` (раздел 3 спецификации). Читатель `game.exe` — `sub_57F610`, разбор задач
//! `sub_5821A0`, условий `sub_5818C0`, наград `sub_580C40`, голоса `sub_5827A0` (все `{ПСК}`;
//! таблица колонок `0x6BEB40` — `{ДИЗ}`).

use super::text::{atoi, calls, cut_voice, is_ident, leftover, quest_ident, squeeze, wav, Sheet};
use super::{LocaleRows, Log, PhaseConds, Reader};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

/// Файлов заданий у 1.8: `quests_<эпизод+1>.txt`.
pub(super) const FILES: usize = 4;

pub(super) fn path(file_no: usize) -> String {
    format!("scripts/quests/quests_{file_no}.txt")
}

pub(super) fn inputs() -> Vec<String> {
    (1..=FILES).map(path).collect()
}

/// Колонки таблицы `0x6BEB40` {ДИЗ}: все 21 обязательны (нет колонки — `CommonCasus`, файл не
/// грузится {ПСК}).
const COL_SYSTEM: &str = "System Name";
const COL_NAME: &str = "Quest Name";
const COL_DEPS: &str = "Dependencies";
const COL_TASKS: &str = "Quest Tasks";
const COL_HOLDER: &str = "Quest Holder";
const COL_AUTOSTART: &str = "Autostart";
const COL_JOURNAL: &str = "Journal message";
const COL_DESCRIPTION: &str = "Description";
const COL_START_MSG: &str = "Start message";
const COL_COMPLETE_MSG: &str = "Complete message";
const COL_INPROGRESS_MSG: &str = "Inprogress message";
const COL_FAILED_MSG: &str = "Failed message";
const COL_PASSED_MSG: &str = "Passed message";
const COL_PASSED_OK_MSG: &str = "Passed OK message";
const COL_COMPLETE_BONUS: &str = "Complete Bonus";
const COL_START_BONUS: &str = "Start Bonus";
const COL_PASSED_OK_BONUS: &str = "Passed OK Bonus";
const COL_FAILED_BONUS: &str = "Failed Bonus";
const COL_PASSED_BONUS: &str = "Passed Bonus";
const COL_PHASE: &str = "Phase";
const COL_AUTOFINISH: &str = "AutoFinish";

const COLUMNS: [&str; 21] = [
    COL_SYSTEM,
    COL_NAME,
    COL_DEPS,
    COL_TASKS,
    COL_HOLDER,
    COL_AUTOSTART,
    COL_JOURNAL,
    COL_DESCRIPTION,
    COL_START_MSG,
    COL_COMPLETE_MSG,
    COL_INPROGRESS_MSG,
    COL_FAILED_MSG,
    COL_PASSED_MSG,
    COL_PASSED_OK_MSG,
    COL_COMPLETE_BONUS,
    COL_START_BONUS,
    COL_PASSED_OK_BONUS,
    COL_FAILED_BONUS,
    COL_PASSED_BONUS,
    COL_PHASE,
    COL_AUTOFINISH,
];

/// Награды в порядке применения `sub_580C40` (порядок видов в функции, не в ячейке).
const BONUS_KINDS: [&str; 9] = [
    "add_hero",
    "remove_hero",
    "give_items",
    "add_news",
    "experience",
    "changephase",
    "alignment",
    "enablelevel",
    "disablelevel",
];

/// Задачи `sub_5821A0`.
const TASK_KINDS: [&str; 5] = ["kill", "dead", "use", "talk", "bring"];

/// Условия `sub_5818C0`.
const DEP_KINDS: [&str; 4] = [
    "hero_in_team",
    "hero_not_in_team",
    "script_scene_finished",
    "quest",
];

/// Сообщение задания: текст для `locale.txt` и голос.
#[derive(Clone)]
struct Message {
    text: String,
    voice: Option<String>,
}

/// `{ПСК}` сообщение не показывается, если ячейка пуста или ровно `-` (`sub_426200(text, "-")`).
fn message(cell: &str) -> Option<Message> {
    let (text, voice) = cut_voice(cell);
    let shown = text.trim();
    if shown.is_empty() || shown == "-" {
        return None;
    }
    Some(Message { text, voice })
}

/// Условие из колонки Dependencies.
enum Dep {
    /// Готовое условие порта.
    Plain(String),
    /// `quest(Q,started)` — ровно «идёт», счётчиком `pc18_run_<Q>` (раздел 3.6).
    Running(String),
}

/// Одна строка таблицы заданий, уже разобранная.
struct Quest {
    name: String,
    raw_name: String,
    header: String,
    holder: Option<String>,
    autostart: bool,
    autofinish: bool,
    phases: Vec<i64>,
    deps: Vec<Dep>,
    tasks: Vec<String>,
    first_talk: Option<String>,
    start_bonus: Vec<String>,
    complete_bonus: Vec<String>,
    failed_bonus: Vec<String>,
    passed_ok_bonus: Vec<String>,
    passed_bonus: Vec<String>,
    /// Герои, которых Start Bonus `add_hero` дал на время задания.
    escorts: Vec<String>,
    start: Option<Message>,
    complete: Option<Message>,
    inprogress: Option<Message>,
    failed: Option<Message>,
    passed: Option<Message>,
    passed_ok: Option<Message>,
    journal: String,
}

impl Quest {
    fn has_record(&self) -> bool {
        let header = self.header.trim();
        !header.is_empty() && header != "-"
    }
}

/// Файл заданий после разбора.
pub(super) struct QuestFile {
    file_no: usize,
    quests: Vec<Quest>,
}

/// Имя-аргумент `.act`: годится — как есть, иначе в журнал и `None`.
fn arg_ident(arg: &str, what: &str, file: &str, quest: &str, log: &mut Log) -> Option<String> {
    let arg = arg.trim();
    if is_ident(arg) {
        Some(arg.to_owned())
    } else {
        log.note(
            file,
            format!("{quest}: {what} {arg:?} не годится для .act, выброшено"),
        );
        None
    }
}

/// `sub_580C40`: награды ячейки в порядке видов. Нераспознанное — в журнал (у `game.exe` молча
/// не находится: `expirirnece`, `gie_items`, …).
fn bonuses(
    cell: &str,
    file: &str,
    quest: &str,
    column: &str,
    log: &mut Log,
) -> (Vec<String>, Vec<String>) {
    let text = squeeze(cell);
    let mut acts = Vec::new();
    let mut heroes = Vec::new();
    let mut spans = Vec::new();
    for kind in BONUS_KINDS {
        for (start, end, arg) in calls(&text, kind) {
            // `add_hero(` — подстрока `force_add_hero(` и т.п. — у game.exe тоже найдётся.
            spans.push((start, end));
            let what = format!("{column} {kind}");
            let act = match kind {
                "experience" => Some(format!("exp({})", atoi(&arg))),
                "changephase" => Some(format!("phase({})", atoi(&arg))),
                "alignment" => {
                    let parts: Vec<&str> = arg.split([';', ',', '.']).collect();
                    let relation = parts.get(2).map(|r| r.trim().to_ascii_lowercase());
                    match (parts.len(), relation.as_deref()) {
                        (3, Some(r @ ("enemy" | "neutral" | "friend"))) => {
                            match (
                                arg_ident(parts[0], &what, file, quest, log),
                                arg_ident(parts[1], &what, file, quest, log),
                            ) {
                                (Some(a), Some(b)) => Some(format!("alignment({a},{b},{r})")),
                                _ => None,
                            }
                        }
                        _ => {
                            log.note(file, format!("{quest}: {what}({arg}) — не три части или отношение не enemy/neutral/friend, выброшено"));
                            None
                        }
                    }
                }
                _ => arg_ident(&arg, &what, file, quest, log).map(|name| {
                    let verb = match kind {
                        "give_items" => "give",
                        "enablelevel" => "enable_level",
                        "disablelevel" => "disable_level",
                        other => other,
                    };
                    if kind == "add_hero" {
                        heroes.push(name.clone());
                    }
                    format!("{verb}({name})")
                }),
            };
            acts.extend(act);
        }
    }
    let rest = leftover(&text, &spans);
    if !rest.is_empty() {
        log.note(file, format!("{quest}: {column}: не распознано {rest:?} — у game.exe этой награды нет, выброшено"));
    }
    (acts, heroes)
}

/// `sub_5821A0`: задачи ячейки. Возвращает задачи порта и первую `talk(...)`.
fn tasks(
    cell: &str,
    holder: Option<&str>,
    file: &str,
    quest: &str,
    log: &mut Log,
) -> (Vec<String>, Option<String>) {
    let text = squeeze(cell);
    let mut found: Vec<(usize, &str, String)> = Vec::new();
    let mut spans = Vec::new();
    for kind in TASK_KINDS {
        for (start, end, arg) in calls(&text, kind) {
            spans.push((start, end));
            found.push((start, kind, arg));
        }
    }
    found.sort_by_key(|(start, ..)| *start);
    let mut out = Vec::new();
    let mut first_talk = None;
    for (_, kind, arg) in found {
        let Some(name) = arg_ident(&arg, &format!("задача {kind}"), file, quest, log) else {
            continue;
        };
        let task = match kind {
            "kill" => format!("kill({name})"),
            "dead" => format!("dead({name})"),
            // `UseSmbTask` у обоих {ПСК}.
            "use" | "talk" => {
                first_talk.get_or_insert_with(|| name.clone());
                format!("talk({name})")
            }
            _ => match holder {
                Some(holder) => format!("bring({name},{holder})"),
                None => {
                    log.note(
                        file,
                        format!("{quest}: bring({name}) без держателя — некому отдать, выброшено"),
                    );
                    continue;
                }
            },
        };
        out.push(task);
    }
    let rest = leftover(&text, &spans);
    if !rest.is_empty() {
        log.note(file, format!("{quest}: задачи: не распознано {rest:?}"));
    }
    (out, first_talk)
}

/// `sub_5818C0`: условия ячейки, в порядке ячейки.
fn deps(cell: &str, file: &str, quest: &str, log: &mut Log) -> Vec<Dep> {
    let text = squeeze(cell);
    let mut found: Vec<(usize, &str, String)> = Vec::new();
    let mut spans = Vec::new();
    for kind in DEP_KINDS {
        for (start, end, arg) in calls(&text, kind) {
            // `quest(` внутри других слов не встречается; `hero_in_team(` не подстрока
            // `hero_not_in_team(`.
            spans.push((start, end));
            found.push((start, kind, arg));
        }
    }
    found.sort_by_key(|(start, ..)| *start);
    let mut out = Vec::new();
    for (_, kind, arg) in found {
        match kind {
            "hero_in_team" | "hero_not_in_team" => {
                if let Some(name) = arg_ident(&arg, kind, file, quest, log) {
                    let verb = if kind == "hero_in_team" {
                        "hero"
                    } else {
                        "nohero"
                    };
                    out.push(Dep::Plain(format!("{verb}({name})")));
                }
            }
            "script_scene_finished" => {
                log.note(
                    file,
                    format!(
                        "{quest}: script_scene_finished({arg}) — у порта нет, условие выброшено"
                    ),
                );
            }
            _ => {
                // Имя — до первой запятой, регистр сохраняется; слово состояния — подстрокой в
                // нижнем регистре в порядке complete, notstarted, started, passed, gone, failed.
                let (name, state) = arg.split_once(',').unwrap_or((arg.as_str(), ""));
                let target = quest_ident(name);
                if !is_ident(&target) {
                    log.note(
                        file,
                        format!("{quest}: quest({arg}) — имя не годится, выброшено"),
                    );
                    continue;
                }
                let state = state.to_ascii_lowercase();
                let dep = if state.contains("complete") {
                    Dep::Plain(format!("completed({target})"))
                } else if state.contains("notstarted") {
                    Dep::Plain(format!("not_started({target})"))
                } else if state.contains("started") {
                    Dep::Running(target)
                } else if state.contains("gone") {
                    Dep::Plain(format!("passed({target})"))
                } else if state.contains("failed") {
                    Dep::Plain(format!("failed({target})"))
                } else {
                    // `passed` и всё прочее — состояние 4 ровно; у порта точного нет.
                    log.note(file, format!("{quest}: quest({arg}) — «ровно пропущено» у порта нет, взято failed() (шире: и провалено)"));
                    Dep::Plain(format!("failed({target})"))
                };
                out.push(dep);
            }
        }
    }
    let rest = leftover(&text, &spans);
    if !rest.is_empty() {
        log.note(file, format!("{quest}: условия: не распознано {rest:?}"));
    }
    out
}

/// Ячейка Phase {ПСК PhaseDependency}: части через `.`, `;`, `,`, каждая — `atoi`; пусто → `{0}`.
pub(super) fn phases(cell: &str) -> Vec<i64> {
    let mut phases: Vec<i64> = cell.split(['.', ';', ',']).map(atoi).collect();
    phases.sort_unstable();
    phases.dedup();
    phases
}

/// Разобрать файл `quests_<file_no>.txt`. `None` — файла нет или нет колонки.
pub(super) fn read(read: &Reader<'_>, file_no: usize, log: &mut Log) -> Option<QuestFile> {
    let file = path(file_no);
    let sheet = super::sheet(read, &file, log)?;
    let mut at = HashMap::new();
    for column in COLUMNS {
        match sheet.col(column) {
            Some(index) => {
                at.insert(column, index);
            }
            None => {
                log.note(&file, format!("нет колонки {column:?} — у game.exe исключение CommonCasus, файл не переведён"));
                return None;
            }
        }
    }
    let cell = |row: &[String], column: &str| Sheet::cell(row, at[column]).to_owned();
    let mut quests: Vec<Quest> = Vec::new();
    for row in &sheet.rows {
        let raw_name = cell(row, COL_SYSTEM).trim().to_owned();
        if raw_name.is_empty() {
            log.note(&file, "строка без System Name выброшена".to_owned());
            continue;
        }
        let mut name = quest_ident(&raw_name);
        if !is_ident(&name) {
            log.note(
                &file,
                format!("имя задания {raw_name:?} не годится для .act, задание выброшено"),
            );
            continue;
        }
        if quests.iter().any(|q| q.name == name) {
            // {ПСК sub_579710} поиск по имени находит первую; вторая живёт под своим именем.
            let renamed = format!("{name}_2");
            log.note(&file, format!("{raw_name}: имя повторяется — вторая запись названа {renamed}, ссылки ведут на первую"));
            name = renamed;
        }
        let holder_cell = cell(row, COL_HOLDER);
        let holder = match holder_cell.trim() {
            "" => None,
            other => arg_ident(other, "держатель", &file, &name, log),
        };
        let (task_list, first_talk) =
            tasks(&cell(row, COL_TASKS), holder.as_deref(), &file, &name, log);
        if task_list.is_empty() {
            log.note(
                &file,
                format!("{name}: задач нет — у порта цель выполнена с начала"),
            );
        }
        let (start_bonus, escorts) = bonuses(
            &cell(row, COL_START_BONUS),
            &file,
            &name,
            COL_START_BONUS,
            log,
        );
        let (complete_bonus, _) = bonuses(
            &cell(row, COL_COMPLETE_BONUS),
            &file,
            &name,
            COL_COMPLETE_BONUS,
            log,
        );
        let (failed_bonus, _) = bonuses(
            &cell(row, COL_FAILED_BONUS),
            &file,
            &name,
            COL_FAILED_BONUS,
            log,
        );
        let (passed_ok_bonus, _) = bonuses(
            &cell(row, COL_PASSED_OK_BONUS),
            &file,
            &name,
            COL_PASSED_OK_BONUS,
            log,
        );
        let (passed_bonus, _) = bonuses(
            &cell(row, COL_PASSED_BONUS),
            &file,
            &name,
            COL_PASSED_BONUS,
            log,
        );
        let description = cell(row, COL_DESCRIPTION);
        if !matches!(description.trim(), "" | "-") {
            log.note(
                &file,
                format!("{name}: Description не переносится (у game.exe не показывается)"),
            );
        }
        quests.push(Quest {
            raw_name: raw_name.clone(),
            header: cell(row, COL_NAME),
            autostart: cell(row, COL_AUTOSTART) == "yes",
            autofinish: cell(row, COL_AUTOFINISH) == "yes",
            phases: phases(&cell(row, COL_PHASE)),
            deps: deps(&cell(row, COL_DEPS), &file, &name, log),
            tasks: task_list,
            first_talk,
            start_bonus,
            complete_bonus,
            failed_bonus,
            passed_ok_bonus,
            passed_bonus,
            escorts,
            start: message(&cell(row, COL_START_MSG)),
            complete: message(&cell(row, COL_COMPLETE_MSG)),
            inprogress: message(&cell(row, COL_INPROGRESS_MSG)),
            failed: message(&cell(row, COL_FAILED_MSG)),
            passed: message(&cell(row, COL_PASSED_MSG)),
            passed_ok: message(&cell(row, COL_PASSED_OK_MSG)),
            journal: cell(row, COL_JOURNAL),
            holder,
            name,
        });
    }
    Some(QuestFile { file_no, quests })
}

/// Задания, которым нужен счётчик «идёт» `pc18_run_<Q>`: на них есть `quest(Q,started)` или их
/// Start Bonus дал временного героя (снять на смене эпизода, только если задание идёт).
pub(super) fn running_counters(files: &[QuestFile]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for quest in files.iter().flat_map(|f| &f.quests) {
        for dep in &quest.deps {
            if let Dep::Running(target) = dep {
                out.insert(target.clone());
            }
        }
        if !quest.escorts.is_empty() {
            out.insert(quest.name.clone());
        }
    }
    out
}

/// Имя счётчика «задание идёт».
pub(super) fn run_counter(quest: &str) -> String {
    format!("pc18_run_{quest}")
}

/// Что файл заданий отдаёт общему `pc18_common.act`: записи журнала (стереть на смене эпизода) и
/// временные герои заданий.
pub(super) struct Leave {
    pub episode: usize,
    pub records: Vec<String>,
    pub escorts: Vec<(String, String)>,
}

/// Вывод одного файла: `.act`, строки `locale.txt`, данные для общего файла.
pub(super) fn emit(
    file: &QuestFile,
    running: &BTreeSet<String>,
    phase_conds: &mut PhaseConds,
    locale: &mut LocaleRows,
    log: &mut Log,
) -> (Vec<u8>, Leave) {
    let source = path(file.file_no);
    let episode = file.file_no - 1;
    let mut act = String::new();
    let _ = write!(
        act,
        "// Переведено из {source} (kdrport, переводчик 1.8). Имена заданий — системные 1.8;\r\n\
         // имя, начинающееся с цифры, получило префикс q_.\r\n\r\n"
    );
    // Запись журнала: ключ у game.exe — сам Quest Name; задания с одним заголовком делят запись.
    let mut record_of: Vec<(String, String)> = Vec::new();
    let mut leave = Leave {
        episode,
        records: Vec::new(),
        escorts: Vec::new(),
    };
    for quest in &file.quests {
        let q = &quest.name;
        let rec = quest.has_record().then(|| {
            match record_of.iter().find(|(header, _)| *header == quest.header) {
                Some((_, rec)) => rec.clone(),
                None => {
                    let rec = format!("{q}q");
                    record_of.push((quest.header.clone(), rec.clone()));
                    leave.records.push(rec.clone());
                    rec
                }
            }
        });
        let speaker = quest
            .holder
            .clone()
            .or_else(|| quest.first_talk.clone())
            .unwrap_or_else(|| "player".to_owned());
        let mut say = |message: &Option<Message>, suffix: &str| -> Option<String> {
            let message = message.as_ref()?;
            let key = format!("{q}_{suffix}");
            locale.add(
                &key,
                &message.text,
                message.voice.as_deref().map(wav).as_deref(),
                log,
                &source,
            );
            Some(format!("say({speaker},{key})"))
        };
        let start_say = say(&quest.start, "start");
        let success_say = say(&quest.complete, "success");
        let failure_say = say(&quest.failed, "failed");
        let passed_ok_say = say(&quest.passed_ok, "passed");
        let passed_say = say(&quest.passed, "failons");
        let remind_say = quest
            .holder
            .as_ref()
            .and_then(|_| say(&quest.inprogress, "remind"));
        if quest.holder.is_none() && quest.inprogress.is_some() {
            log.note(&source, format!("{q}: Inprogress без держателя — у game.exe не звучит (напоминание только при разговоре с держателем)"));
        }
        if let Some(rec) = &rec {
            locale.add(&format!("{q}_header"), &quest.header, None, log, &source);
            locale.add(&format!("{q}_entry"), &quest.journal, None, log, &source);
            let _ = rec;
        }
        let counter = running.contains(q).then(|| run_counter(q));
        let erase = rec.as_ref().map(|rec| format!("eraserec({rec})"));
        let remove_escorts: Vec<String> = quest
            .escorts
            .iter()
            .map(|hero| format!("remove_hero({hero})"))
            .collect();
        let on_start: Vec<String> = counter
            .iter()
            .map(|c| format!("inc({c})"))
            .chain(start_say)
            .chain(quest.start_bonus.iter().cloned())
            .chain(
                rec.as_ref()
                    .map(|rec| format!("addrec({rec},{q}_header,{q}_entry)")),
            )
            .collect();
        let ending = |say: Option<String>, bonus: &[String], escorts: bool| -> Vec<String> {
            let mut parts: Vec<String> = Vec::new();
            if escorts {
                parts.extend(counter.iter().map(|c| format!("dec({c})")));
            }
            parts.extend(say);
            // `{ДИЗ sub_57B260}`: стартовые бонусы снимаются (слот +4 списка `+8`; у `add_hero` —
            // `sub_580B60` → `sub_57F530`) ДО наград нового состояния (`sub_57B0F0`). Иначе
            // `samlee_08` (Start и Complete — оба `add_hero(dinara)`) выдавал Динару и тут же
            // снимал её — она пропадала из отряда (замечание владельца).
            // `{ВЫВ ПОРТА}` решение владельца: временный спутник, которого награда того же задания
            // берёт в отряд снова (`samlee_08`: `add_hero(dinara)` и в Start, и в Complete), просто
            // остаётся — без снятия и повторного вопроса «Взять в отряд?». У game.exe он снимается
            // и спрашивается заново (`sub_580B60` → `sub_57F530`, затем `sub_580930`).
            let kept: Vec<&String> = quest
                .escorts
                .iter()
                .filter(|hero| escorts && bonus.contains(&format!("add_hero({hero})")))
                .collect();
            if escorts {
                parts.extend(
                    remove_escorts
                        .iter()
                        .filter(|line| {
                            !kept
                                .iter()
                                .any(|hero| **line == format!("remove_hero({hero})"))
                        })
                        .cloned(),
                );
            }
            parts.extend(
                bonus
                    .iter()
                    .filter(|line| {
                        !kept
                            .iter()
                            .any(|hero| **line == format!("add_hero({hero})"))
                    })
                    .cloned(),
            );
            parts.extend(erase.clone());
            parts
        };
        // Из состояния 1 уходят success и failure: там счётчик «идёт» и временные герои
        // (`sub_57B260`, слот 1 Start-бонусов). complons/failons идут мимо состояния 1.
        // `{ДИЗ sub_57B260}` переход в состояние 3: СНАЧАЛА сообщение Complete, потом вопрос «отдать
        // предметы?» (`BringItemsTask` vtable `0x65C42C`, слот `sub_580620`, `qqs_want_give_item`;
        // «нет» — выход без наград, реплика прозвучит снова), и только затем `sub_57B0F0`: награды,
        // изъятие (`sub_580710`), журнал. У машины порта `on success` идёт ПОСЛЕ «да» и изъятия,
        // поэтому реплика задания с `bring` уходит в `on pre_success` (ждёт закрытия окна, затем
        // вопрос) — замечание владельца «предмет отдаётся раньше, чем NPC говорит».
        let has_bring = quest.tasks.iter().any(|task| task.starts_with("bring("));
        let (pre_success_say, success_say) = if has_bring {
            (success_say, None)
        } else {
            (None, success_say)
        };
        let on_success = ending(success_say, &quest.complete_bonus, true);
        let on_failure = ending(failure_say, &quest.failed_bonus, true);
        let on_complons = ending(passed_ok_say, &quest.passed_ok_bonus, false);
        let on_failons = ending(passed_say, &quest.passed_bonus, false);

        let mut depends = vec![phase_conds.name(episode, &quest.phases)];
        for dep in &quest.deps {
            depends.push(match dep {
                Dep::Plain(cond) => cond.clone(),
                Dep::Running(target) => format!("{} = 1", run_counter(target)),
            });
        }
        if quest.raw_name != *q {
            let _ = write!(act, "// {}\r\n", quest.raw_name);
        }
        let _ = write!(act, "quest {q} =\r\n");
        let field = |act: &mut String, name: &str, value: &str| {
            let _ = write!(act, "\t{name}\t:\t{value};\r\n");
        };
        field(&mut act, "depends_on", &depends.join(" & "));
        if !quest.tasks.is_empty() {
            field(&mut act, "task\t", &quest.tasks.join(" "));
        }
        if let Some(holder) = &quest.holder {
            if !quest.autostart {
                field(&mut act, "start_task", &format!("talk({holder})"));
            }
            if !quest.autofinish {
                field(&mut act, "end_task", &format!("talk({holder})"));
            }
            field(&mut act, "holder\t", holder);
            if remind_say.is_some() {
                field(&mut act, "remind\t", &format!("on_talk({holder})"));
            }
        }
        for (hook, parts) in [
            ("on start", &on_start),
            ("on success", &on_success),
            ("on failure", &on_failure),
        ] {
            if !parts.is_empty() {
                field(&mut act, hook, &parts.join(" & "));
            }
        }
        if let Some(remind) = &remind_say {
            field(&mut act, "on remind", remind);
        }
        if let Some(say) = &pre_success_say {
            field(&mut act, "on pre_success", say);
        }
        for (hook, parts) in [("on complons", &on_complons), ("on failons", &on_failons)] {
            if !parts.is_empty() {
                field(&mut act, hook, &parts.join(" & "));
            }
        }
        act.push_str(".\r\n\r\n");
        for hero in &quest.escorts {
            leave.escorts.push((q.clone(), hero.clone()));
        }
    }
    (super::text::encode(&act), leave)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_cells_split_on_three_separators_and_empty_is_zero() {
        assert_eq!(phases("0;1;2;3"), vec![0, 1, 2, 3]);
        assert_eq!(phases("0,1,2,3"), vec![0, 1, 2, 3]);
        assert_eq!(phases(""), vec![0]);
        assert_eq!(phases("2"), vec![2]);
    }

    #[test]
    fn a_dash_or_empty_message_is_not_shown() {
        assert!(message("-").is_none());
        assert!(message("").is_none());
        let shown = message("Привет $(quests/a/b)").expect("shown");
        assert_eq!(shown.text, "Привет");
        assert_eq!(shown.voice.as_deref(), Some("quests/a/b"));
    }

    #[test]
    fn rewards_follow_the_kind_order_and_typos_are_dropped() {
        let mut log = Log::default();
        let (acts, heroes) = bonuses(
            "changephase(1), alignment(player,samlee,ENEMY); add_news(news_06_ug) expirirnece(100) add_hero(moru)",
            "f",
            "q",
            "Complete Bonus",
            &mut log,
        );
        assert_eq!(
            acts,
            vec![
                "add_hero(moru)",
                "add_news(news_06_ug)",
                "phase(1)",
                "alignment(player,samlee,enemy)"
            ]
        );
        assert_eq!(heroes, vec!["moru"]);
        assert!(log
            .lines()
            .iter()
            .any(|line| line.contains("expirirnece(100)")));
    }

    #[test]
    fn tasks_are_found_as_substrings_and_use_is_talk() {
        let mut log = Log::default();
        let (list, first) = tasks("kill(a), use(b) bring(item)", Some("h"), "f", "q", &mut log);
        assert_eq!(list, vec!["kill(a)", "talk(b)", "bring(item,h)"]);
        assert_eq!(first.as_deref(), Some("b"));
    }

    #[test]
    fn dependencies_keep_cell_order_and_notstarted_is_not_started() {
        let mut log = Log::default();
        let list = deps(
            "quest (syndicate_05a, gone), hero_in_team(job), quest(syndicate_06a,notstarted), quest(03_13,started)",
            "f",
            "q",
            &mut log,
        );
        let text: Vec<String> = list
            .iter()
            .map(|dep| match dep {
                Dep::Plain(c) => c.clone(),
                Dep::Running(q) => format!("run {q}"),
            })
            .collect();
        assert_eq!(
            text,
            vec![
                "passed(syndicate_05a)",
                "hero(job)",
                "not_started(syndicate_06a)",
                "run q_03_13"
            ]
        );
    }
}
