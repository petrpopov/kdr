//! Человекочитаемые HTML-отчёты прогона: `report.html` рядом с `report.json` и сводный
//! `index.html` для прогона каталога сценариев.
//!
//! Файлы самодостаточные: inline CSS, ни внешних зависимостей, ни JS-фреймворков; вся
//! интерактивность — нативные `<details>` (сворачиваются, но читаются и раскрытыми).
//! Всё по-русски; тексты шагов — те же заметки, что печатает stdout, плюс контекст
//! провала: последние события трейса, состояние мира, подсказка.
use crate::runner::{RunOutcome, StepContext, StepOutcome};
use kdgame::level::scene::{BodySnapshot, TraceEvent, WorldSnapshot};
use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Русские названия видов событий трассы — для описаний и сводки.
fn kind_title(kind: &str) -> &'static str {
    match kind {
        "shot_start" => "выстрел начат",
        "shot_hit" => "пуля попала",
        "shot_done" => "выстрел завершён",
        "walk_start" => "движение началось",
        "walk_end" => "движение закончилось",
        "enemy_spotted" => "замечен враг, ходьба прервана",
        "turn_start" => "ход начался",
        "turn_end" => "ход завершён",
        "spawn" => "спавн тела",
        "death" => "тело погибло",
        "relation" => "смена отношения",
        "screen" => "смена экрана",
        "door" => "дверь поехала",
        _ => "событие",
    }
}

/// Экранировать текст по правилам HTML (текстовые узлы и атрибуты).
#[must_use]
pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Текущая дата и время UTC строкой (в workspace нет time/chrono — гражданский календарь
/// считаем по алгоритму Говарда Антта).
#[must_use]
pub fn now_utc_string() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400) as i64);
    let rem = secs.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Гражданская дата из числа дней с эпохи (Hinnant, `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

fn seconds_text(elapsed: Duration) -> String {
    format!("{:.1} с", elapsed.as_secs_f32())
}

/// CSS отчётов — один на оба файла (report и index).
const STYLE: &str = r#"
:root { --ok: #1a7f37; --fail: #cf222e; --ink: #1f2328; --muted: #59636e;
        --line: #d1d9e0; --bg: #ffffff; --soft: #f6f8fa; --code-bg: #f6f8fa; }
* { box-sizing: border-box; }
body { font: 15px/1.55 -apple-system, "Segoe UI", Roboto, sans-serif;
       color: var(--ink); background: var(--bg); margin: 0; padding: 24px; }
main { max-width: 1100px; margin: 0 auto; }
h1 { font-size: 22px; margin: 0 0 4px; }
h2 { font-size: 17px; margin: 28px 0 8px; }
.badge { display: inline-block; padding: 2px 12px; border-radius: 999px;
         font-weight: 600; font-size: 14px; color: #fff; vertical-align: middle; }
.badge.ok { background: var(--ok); }
.badge.fail { background: var(--fail); }
.meta { color: var(--muted); font-size: 14px; margin: 6px 0 0; }
.meta b { color: var(--ink); font-weight: 600; }
table { border-collapse: collapse; width: 100%; margin-top: 8px; font-size: 14px; }
th, td { border: 1px solid var(--line); padding: 6px 10px; text-align: left;
         vertical-align: top; }
th { background: var(--soft); font-weight: 600; white-space: nowrap; }
tr:hover td { background: var(--soft); }
td.num { text-align: right; white-space: nowrap; }
td.center { text-align: center; }
code, .mono { font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
              font-size: 13px; }
code { background: var(--code-bg); padding: 1px 5px; border-radius: 4px; }
.ok-word { color: var(--ok); font-weight: 600; }
.fail-word { color: var(--fail); font-weight: 600; }
details { margin: 6px 0 0; }
details > div { background: var(--soft); border: 1px solid var(--line);
                border-radius: 6px; padding: 10px 12px; margin-top: 6px; }
details pre { margin: 4px 0; white-space: pre-wrap; font-size: 12.5px;
              font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace; }
summary { cursor: pointer; color: var(--fail); font-weight: 600; }
.hint { color: var(--muted); }
.fatal { border: 1px solid var(--fail); border-radius: 6px; padding: 10px 12px;
         margin: 16px 0 0; color: var(--fail); }
.footer { color: var(--muted); font-size: 13px; margin-top: 28px;
          border-top: 1px solid var(--line); padding-top: 10px; }
a { color: #0969da; text-decoration: none; }
a:hover { text-decoration: underline; }
"#;

/// Имя тела в человекочитаемом виде: `#7 patrol_drone (Патрульный дрон)`.
fn body_label(number: usize, snapshot: Option<&WorldSnapshot>) -> String {
    let Some(snapshot) = snapshot else {
        return format!("#{number}");
    };
    match snapshot.bodies.iter().find(|body| body.number == number) {
        Some(body) => {
            if body.display_name.is_empty() || body.display_name == body.sys_name {
                format!("#{number} {}", body.sys_name)
            } else {
                format!("#{number} {} ({})", body.sys_name, body.display_name)
            }
        }
        None => format!("#{number}"),
    }
}

/// Одно событие трейса по-человечески: «тик 305 · выстрел начат — #7 patrol_drone → #12 crusader».
#[must_use]
pub fn describe_event(event: &TraceEvent, snapshot: Option<&WorldSnapshot>) -> String {
    let mut line = format!("тик {} · {}", event.tick, kind_title(&event.kind));
    let actor = event.actor.map(|number| body_label(number, snapshot));
    let target = event.target.map(|number| body_label(number, snapshot));
    match (actor, target) {
        (Some(actor), Some(target)) => {
            line.push_str(&format!(" — {actor} → {target}"));
        }
        (Some(actor), None) => line.push_str(&format!(" — {actor}")),
        (None, Some(target)) => line.push_str(&format!(" — по {target}")),
        (None, None) => {}
    }
    if !event.data.is_empty() {
        line.push_str(&format!(" ({})", event.data));
    }
    line
}

/// Подсказка к провалу — по виду команды (эвристики, не приговор).
fn hint_for(line: &str) -> &'static str {
    if line.starts_with("wait screen") {
        "если экран в принципе достижим — увеличь `timeout`; если сцена застряла в \
         `film` — добавь `skip_film`; если `diagnostic` — уровень не загрузился, смотри \
         фатальную ошибку и trace.jsonl"
    } else if line.starts_with("wait until") || line.starts_with("expect") {
        "проверь фильтры условия по `dump bodies` (имена, подгруппы, стороны); если событие \
         просто ещё не успело — увеличь `timeout`; если событие невозможно в принципе — \
         условие не выполнится никогда (см. пояснение шага)"
    } else if line.starts_with("click ui") {
        "имя кнопки/виджета — из списка живых кнопок в пояснении шага; имена с пробелами \
         бери в кавычки"
    } else if line.starts_with("click world") {
        "камера смотрит в другое место карты: наведи её `sandbox select <имя>` + \
         `press Space`, затем повтори клик по гексу"
    } else if line.starts_with("click body") {
        "тело не в кадре: `sandbox select <имя>` + `press Space`, затем клик; для клика \
         «использовать» добавь `alt`"
    } else if line.starts_with("click icon") {
        "значок врага рисуется, только когда враг виден: проверь зрение/позицию камерой"
    } else if line.starts_with("trace has") {
        "события нет в трассе: проверь, что действие началось вообще (walk_start/shot_start), \
         и что `actor~` называет тело или его подкоманду"
    } else if line.starts_with("sandbox") {
        "sandbox-шов отказал: проверь, что игра загружена (wait screen game) и тело существует \
         (dump bodies)"
    } else {
        "смотри пояснение шага и последние события трейса ниже; сырые события — в trace.jsonl"
    }
}

/// Блок контекста провала: события трейса, состояние мира, подсказка.
fn fail_context_html(context: &StepContext) -> String {
    let mut html = String::from("<details open><summary>контекст провала</summary><div>");
    if !context.trace_tail.is_empty() {
        html.push_str("<b>Последние события трейса:</b><pre>");
        for event in &context.trace_tail {
            html.push_str(&esc(event));
            html.push('\n');
        }
        html.push_str("</pre>");
    }
    if let Some(world) = &context.world {
        html.push_str("<b>Мир на момент провала:</b><pre>");
        html.push_str(&esc(world));
        html.push_str("</pre>");
    }
    html.push_str(&format!(
        "<p class=\"hint\"><b>Подсказка:</b> {}</p>",
        hint_for(&context.step_line)
    ));
    html.push_str("</div></details>");
    html
}

/// Таблица шагов в порядке исполнения.
fn steps_table(steps: &[StepOutcome]) -> String {
    let mut html = String::from(
        "<table><tr><th>№</th><th>строка</th><th>команда</th><th>итог</th><th>время</th>\
         <th>что произошло</th></tr>",
    );
    for (index, step) in steps.iter().enumerate() {
        let (mark, class) = if step.ok {
            ("✅", "ok-word")
        } else {
            ("❌", "fail-word")
        };
        html.push_str(&format!(
            "<tr><td class=\"num\">{}</td><td class=\"num\">{}</td>\
             <td><code>{}</code></td><td class=\"center {class}\">{mark}</td>\
             <td class=\"num\">{} мс</td><td>{}</td></tr>",
            index + 1,
            step.line_no,
            esc(&step.line),
            step.millis,
            esc(&step.note),
        ));
        if !step.ok {
            if let Some(context) = &step.context {
                html.push_str(&format!(
                    "<tr><td></td><td colspan=\"5\">{}</td></tr>",
                    fail_context_html(context)
                ));
            }
        }
    }
    html.push_str("</table>");
    html
}

/// Сводка событий прогона по видам — чтобы листать не трейс.
fn events_summary(counts: &BTreeMap<String, usize>) -> String {
    if counts.is_empty() {
        return "<p class=\"hint\">Событий в трейсе нет: сцена не дошла до игры или уровень \
                пуст.</p>"
            .to_owned();
    }
    let mut html = String::from("<table><tr><th>событие</th><th>сколько</th></tr>");
    for (kind, count) in counts {
        html.push_str(&format!(
            "<tr><td>{} <code>{}</code></td><td class=\"num\">{count}</td></tr>",
            kind_title(kind),
            esc(kind),
        ));
    }
    html.push_str("</table>");
    html
}

/// Отчёт одного прогона: `report.html`.
#[must_use]
pub fn report(outcome: &RunOutcome, rng_seed: Option<i64>, date: &str) -> String {
    let (verdict, badge) = if outcome.ok {
        ("ПРОЙДЕН", "ok")
    } else {
        ("ПРОВАЛ", "fail")
    };
    let seed = rng_seed
        .map(|seed| format!("<b>{seed}</b>"))
        .unwrap_or_else(|| "закреплённое в библиотеке (сценарий без -rngseed)".to_owned());
    let mut html = format!(
        "<!doctype html>\n<html lang=\"ru\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{} — {verdict}</title><style>{STYLE}</style></head><body><main>\
         <h1>Сценарий <code>{}</code> <span class=\"badge {badge}\">{verdict}</span></h1>\
         <p class=\"meta\">дата: <b>{date}</b> · время прогона: <b>{}</b> · \
         шагов исполнено: <b>{}</b>{} · тиков: <b>{}</b> · зерно RNG: {seed}</p>",
        esc(&outcome.name),
        esc(&outcome.name),
        seconds_text(outcome.elapsed),
        outcome.steps.len(),
        outcome
            .steps_planned
            .filter(|planned| *planned != outcome.steps.len())
            .map_or_else(String::new, |planned| format!(" из {planned}")),
        outcome.ticks,
    );
    if let Some(fatal) = &outcome.fatal {
        html.push_str(&format!(
            "<div class=\"fatal\"><b>Фатальная ошибка</b> — прогон не состоялся: {}</div>",
            esc(fatal)
        ));
    }
    html.push_str("<h2>Шаги по порядку</h2>");
    html.push_str(&steps_table(&outcome.steps));
    html.push_str("<h2>События прогона</h2>");
    html.push_str(&events_summary(&outcome.event_counts));
    html.push_str(
        "<p class=\"footer\">Сырые данные рядом: <code>report.json</code> (машинный итог), \
         <code>trace.jsonl</code> (вся трасса, по строке на событие). Сводка каталога — \
         <a href=\"index.html\">index.html</a>.</p>",
    );
    html.push_str("</main></body></html>");
    html
}

/// Строка сводного индекса — минимум, который родитель знает о прогоне, исполненном
/// ОТДЕЛЬНЫМ процессом: exit-код плюс числовые поля его `report.json` и число строк
/// `trace.jsonl`.
#[derive(Debug, Clone)]
pub struct IndexRow {
    pub name: String,
    pub ok: bool,
    /// Время прогона в миллисекундах (из `report.json`).
    pub millis: u64,
    pub ticks: u64,
    pub steps: usize,
    /// Шагов в сценарии всего (из `report.json`); `None` — прогон не начался.
    pub planned: Option<usize>,
    /// Событий в трейсе (строк `trace.jsonl`).
    pub events: usize,
    /// Прогон не состоялся вовсе (boot не удался, сценарий не разобрался).
    pub fatal: bool,
}

/// Сводный отчёт каталога: `index.html`. Ссылки относительные (`<имя>/report.html`).
#[must_use]
pub fn index(rows: &[IndexRow], date: &str) -> String {
    let failed = rows.iter().filter(|row| !row.ok).count();
    let (verdict, badge) = if failed == 0 {
        ("ВСЕ ПРОЙДЕНЫ".to_owned(), "ok")
    } else {
        (format!("ПРОВАЛЕНЫ: {failed} из {}", rows.len()), "fail")
    };
    let mut html = format!(
        "<!doctype html>\n<html lang=\"ru\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Сценарии — {verdict}</title><style>{STYLE}</style></head><body><main>\
         <h1>Сводка прогонов <span class=\"badge {badge}\">{verdict}</span></h1>\
         <p class=\"meta\">дата: <b>{date}</b> · сценариев: <b>{}</b> · каждый прогнан \
         отдельным процессом (изоляция состояния запуска)</p>\
         <table><tr><th>сценарий</th><th>итог</th><th>время</th><th>тики</th>\
         <th>шаги</th><th>событий в трейсе</th></tr>",
        rows.len(),
    );
    for row in rows {
        let (mark, class) = if row.ok {
            ("ПРОЙДЕН", "ok-word")
        } else {
            ("ПРОВАЛ", "fail-word")
        };
        html.push_str(&format!(
            "<tr><td><a href=\"{}/report.html\"><code>{}</code></a>{}</td>\
             <td class=\"center {class}\">{mark}</td>\
             <td class=\"num\">{:.1} с</td><td class=\"num\">{}</td>\
             <td class=\"num\">{}/{}</td><td class=\"num\">{}</td></tr>",
            esc(&row.name),
            esc(&row.name),
            if row.fatal {
                " <span class=\"fail-word\">(фатально)</span>"
            } else {
                ""
            },
            row.millis as f64 / 1000.0,
            row.ticks,
            row.steps,
            row.planned.unwrap_or(row.steps),
            row.events,
        ));
    }
    html.push_str("</table>");
    html.push_str(
        "<p class=\"footer\">Каждая ссылка ведёт на человекочитаемый отчёт прогона \
         (<code>report.html</code>); рядом с ним — <code>report.json</code> и \
         <code>trace.jsonl</code>.</p>",
    );
    html.push_str("</main></body></html>");
    html
}

/// Таблица тел для блока «мир на момент провала» (использует [`crate::runner::bodies_table`]).
#[must_use]
pub fn world_state_text(snapshot: &WorldSnapshot, screen: &str, turn: Option<&str>) -> String {
    let mut text = format!("экран: {screen}\nход: {}\n", turn.unwrap_or("не стартовал"));
    let alive = snapshot.bodies.iter().filter(|body| !body.is_gone).count();
    text.push_str(&format!(
        "живых тел: {} (всего {})\n",
        alive,
        snapshot.bodies.len()
    ));
    text.push('\n');
    // Таблица тел — та же, что печатает `dump bodies`, только живые сверху.
    let mut bodies: Vec<&BodySnapshot> = snapshot.bodies.iter().collect();
    bodies.sort_by_key(|body| (body.is_gone, body.number));
    for body in bodies.iter().take(60) {
        text.push_str(&format!(
            "#{:>3} {:<22} hex={:<6} team={:<10} hp={:<5} mp={:<4} target={:<5} {}\n",
            body.number,
            body.sys_name,
            body.hex,
            body.team,
            body.hp.map_or("—".to_owned(), |hp| hp.to_string()),
            body.mp.map_or("—".to_owned(), |mp| mp.to_string()),
            body.target
                .map_or("—".to_owned(), |target| target.to_string()),
            if body.is_gone { "мёртв" } else { "" },
        ));
    }
    if bodies.len() > 60 {
        text.push_str(&format!("… и ещё {} тел\n", bodies.len() - 60));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_covers_html_specials() {
        assert_eq!(esc("a<b>&\"'"), "a&lt;b&gt;&amp;&quot;&#39;");
    }

    #[test]
    fn civil_date_matches_known_days() {
        // 1970-01-01 = день 0; 2026-09-03 = 20699 дней с эпохи (проверено `date -r 20699`).
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_699), (2026, 9, 3));
    }

    #[test]
    fn report_contains_verdict_steps_and_no_external_urls() {
        let step_ok = StepOutcome {
            line_no: 1,
            line: "launch -level h_house".to_owned(),
            ok: true,
            note: "игра запущена (boot без окна)".to_owned(),
            millis: 12,
            context: None,
        };
        let step_fail = StepOutcome {
            line_no: 2,
            line: "expect bodies where subteam=police count>=39".to_owned(),
            ok: false,
            note: "живых 38, у всех есть цель — условие count>=39 невыполнимо".to_owned(),
            millis: 5,
            context: Some(StepContext {
                trace_tail: vec!["тик 305 · выстрел начат — #7 police → #12 crusader".to_owned()],
                world: Some("экран: Game\nживых тел: 38".to_owned()),
                step_line: "expect bodies where subteam=police count>=39".to_owned(),
            }),
        };
        let outcome = RunOutcome {
            name: "demo".to_owned(),
            ok: false,
            ticks: 320,
            elapsed: Duration::from_millis(24_200),
            steps: vec![step_ok, step_fail],
            steps_planned: Some(2),
            fatal: None,
            event_counts: BTreeMap::from([("shot_start".to_owned(), 4), ("death".to_owned(), 1)]),
        };
        let html = report(&outcome, Some(4242), "2026-09-03 12:00:00 UTC");
        assert!(html.contains("ПРОВАЛ"), "итог на видном месте");
        assert!(
            html.contains("expect bodies where subteam=police count&gt;=39"),
            "команда как в сценарии, экранированная"
        );
        assert!(html.contains("count&gt;=39 невыполнимо"), "пояснение шага");
        assert!(html.contains("контекст провала"), "раскрытый блок провала");
        assert!(html.contains("тик 305"), "событие трейса человекочитаемо");
        assert!(html.contains("зерно RNG: <b>4242</b>"));
        assert!(html.contains("выстрел начат"), "сводка событий по-русски");
        assert!(!html.contains("http://"), "внешних зависимостей нет");
        assert!(!html.contains("https://"), "внешних зависимостей нет");
        assert!(!html.contains("<script"), "JS нет — читается без него");
    }

    #[test]
    fn index_links_are_relative() {
        let row = IndexRow {
            name: "demo".to_owned(),
            ok: true,
            millis: 1_500,
            ticks: 10,
            steps: 3,
            planned: Some(3),
            events: 21,
            fatal: false,
        };
        let html = index(&[row], "2026-09-03 12:00:00 UTC");
        assert!(html.contains("ВСЕ ПРОЙДЕНЫ"));
        assert!(
            html.contains("href=\"demo/report.html\""),
            "ссылка относительная"
        );
        assert!(
            html.contains("отдельным процессом"),
            "изоляция прогонов названа"
        );
        assert!(!html.contains("http://"));
    }

    #[test]
    fn index_counts_failures() {
        let rows = |ok: bool| IndexRow {
            name: format!("s{ok}"),
            ok,
            millis: 1,
            ticks: 1,
            steps: 1,
            planned: Some(1),
            events: 0,
            fatal: false,
        };
        let html = index(
            &[rows(true), rows(false), rows(false)],
            "2026-09-03 12:00:00 UTC",
        );
        assert!(
            html.contains("ПРОВАЛЕНЫ: 2 из 3"),
            "общая строка называет счёт провалов"
        );
    }

    #[test]
    fn events_are_described_in_russian() {
        let event = TraceEvent {
            tick: 42,
            seconds: 0.7,
            kind: "shot_start".to_owned(),
            actor: Some(7),
            target: Some(12),
            data: "weapon=rifle".to_owned(),
        };
        let text = describe_event(&event, None);
        assert!(text.contains("тик 42"), "{text}");
        assert!(text.contains("выстрел начат"), "{text}");
        assert!(text.contains("#7"), "{text}");
        assert!(text.contains("#12"), "{text}");
    }
}
