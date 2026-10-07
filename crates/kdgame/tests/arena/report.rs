//! Случай полигона, его сводка, проверки здравого смысла и отчёт в `target/arena/`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::duel::{Door, ShotRecord};
use crate::roster::{Shooter, State, TargetKind};

/// Одна клетка матрицы: стрелок × состояние × цель × дистанция, серия выстрелов.
#[derive(Debug, Clone)]
pub struct Case {
    pub shooter: Shooter,
    pub state: State,
    pub target: TargetKind,
    /// Метка дистанции («вплотную», «средняя» …) и запрошенное расстояние.
    pub distance_label: &'static str,
    pub distance: f32,
    /// Фактическое расстояние на полосе.
    pub actual: f32,
    pub door: Door,
    pub shots: Vec<ShotRecord>,
    /// Почему серия не состоялась (стрелок/цель не посажены, взлом не удался).
    pub setup_error: Option<String>,
    /// Место под эталон оригинала (этап 2, Frida): ожидаемая доля попаданий/урон. Пока пусто.
    pub reference: Option<String>,
    /// Место под снимок кадра (этап 3, GPU): путь PNG. Пока пусто.
    pub snapshot: Option<String>,
}

/// Сводка серии.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    pub shots: usize,
    pub started: usize,
    pub refusals: BTreeSet<String>,
    pub bullets: usize,
    pub landed: usize,
    pub accuracy_mean: f32,
    pub hp_lost: i32,
    pub mp_lost: i32,
    pub accuracy_lost: f32,
    pub deaths: usize,
    pub damage_by_kind: std::collections::BTreeMap<String, i32>,
    pub mp_spent_mean: f32,
    pub rounds_spent: i32,
    pub flight_mean: Option<f32>,
    pub effects: BTreeSet<String>,
    pub sounds: BTreeSet<String>,
    pub clips: BTreeSet<String>,
    pub damage_lines: usize,
    pub smashed: usize,
}

impl Case {
    #[must_use]
    pub fn summary(&self) -> Summary {
        let mut s = Summary {
            shots: self.shots.len(),
            ..Summary::default()
        };
        let mut accuracy_sum = 0u32;
        let mut mp_sum = 0;
        let mut flights = Vec::new();
        for shot in &self.shots {
            if shot.started {
                s.started += 1;
            }
            if let Some(refusal) = &shot.refusal {
                s.refusals.insert(refusal.clone());
            }
            for (landed, accuracy) in &shot.bullets {
                s.bullets += 1;
                accuracy_sum += accuracy;
                if *landed {
                    s.landed += 1;
                }
            }
            s.hp_lost += (shot.hp_before - shot.hp_after).max(0);
            s.mp_lost += shot.target_mp_lost.max(0);
            s.accuracy_lost += shot.target_accuracy_lost;
            if shot.died {
                s.deaths += 1;
            }
            for line in &shot.damage {
                for (kind, after) in parse_damage(line) {
                    *s.damage_by_kind.entry(kind).or_default() += after;
                }
            }
            mp_sum += shot.mp_spent;
            s.rounds_spent += shot.rounds_spent.unwrap_or(0);
            if let Some(flight) = shot.flight {
                flights.push(flight);
            }
            s.effects.extend(shot.effects.iter().cloned());
            s.sounds.extend(shot.sounds.iter().cloned());
            s.clips.extend(shot.shooter_clips.iter().cloned());
            s.damage_lines += shot
                .messages
                .iter()
                .filter(|line| line.contains("Повреждение") || line.contains("Смерть"))
                .count();
            s.smashed += shot.smashed.len();
        }
        if s.bullets > 0 {
            s.accuracy_mean = accuracy_sum as f32 / s.bullets as f32;
        }
        if s.shots > 0 {
            s.mp_spent_mean = mp_sum as f32 / s.shots as f32;
        }
        if !flights.is_empty() {
            s.flight_mean = Some(flights.iter().sum::<f32>() / flights.len() as f32);
        }
        s
    }

    /// Проверки здравого смысла: каждая строка — нарушение, которое роняет полигон.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(error) = &self.setup_error {
            if self.state == State::Hacked && error.contains("взлом") {
                // Взлом мог честно не удаться (шанс < 1) — это не нарушение, а пометка в отчёте.
                return out;
            }
            out.push(format!("серия не состоялась: {error}"));
            return out;
        }
        let s = self.summary();
        if s.shots > 0 && s.started == 0 {
            let silent: Vec<&String> = s
                .refusals
                .iter()
                .filter(|reason| {
                    reason.starts_with("клик")
                        || reason.contains("не названа")
                        || reason.contains("выделить")
                })
                .collect();
            if !silent.is_empty() {
                out.push(format!(
                    "приказ ни разу не дал выстрела: {}",
                    silent
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join("; ")
                ));
            }
        }
        for shot in &self.shots {
            if shot.started
                && shot.bullets.is_empty()
                && shot.refusal.is_none()
                && shot.smashed.is_empty()
            {
                out.push(
                    "выстрел начался, но ни попадания, ни промаха, ни отказа с причиной".to_owned(),
                );
                break;
            }
        }
        if s.landed > 0
            && s.hp_lost == 0
            && s.mp_lost == 0
            && s.accuracy_lost == 0.0
            && s.deaths == 0
        {
            out.push(format!(
                "{} попаданий, а урона нет ни по ОЗ, ни по очкам хода, ни по точности",
                s.landed
            ));
        }
        if self.state == State::Hacked
            && self.distance_label == "вплотную"
            && s.started > 0
            && s.hp_lost == 0
            && s.mp_lost == 0
            && s.accuracy_lost == 0.0
            && s.deaths == 0
        {
            out.push("взломанный стрелок вплотную ни при одном зерне не нанёс урона".to_owned());
        }
        if (s.hp_lost > 0 || s.mp_lost > 0 || s.accuracy_lost > 0.0) && s.damage_lines == 0 {
            out.push("урон есть, а строки «Повреждение» в ленте событий нет".to_owned());
        }
        if s.started > 0 && !self.shooter.shot_sound.is_empty() && s.sounds.is_empty() {
            out.push(format!(
                "выстрел без звука (в данных {:?})",
                self.shooter.shot_sound
            ));
        }
        if s.started > 0 && !self.shooter.effects.is_empty() && s.effects.is_empty() {
            out.push(format!(
                "выстрел без эффектов (в данных {:?})",
                self.shooter.effects
            ));
        }
        if s.started > 0 && s.clips.is_empty() {
            out.push("стрелок не сыграл клип выстрела".to_owned());
        }
        out
    }

    /// Известное ОТКРЫТОЕ расхождение: нарушение остаётся в отчёте с причиной, но полигон не роняет. Каждая запись — с доказательством, почему это не починено в этом этапе.
    #[must_use]
    pub fn known_open(&self, problem: &str) -> Option<&'static str> {
        if problem.starts_with("выстрел без эффектов")
            && self
                .shooter
                .effects
                .iter()
                .all(|name| name.starts_with("flash_"))
        {
            return Some(
                "открыто: вспышку выстрела порт не играет ни у оружия, ни у техники — колонки `flash_effect` (`tech.txt`, поле +284, парсер sub_51A610) и `flash_effect_name` (`weapons.txt`, поле +232, парсер sub_5401D0) читаются, но проигрывателя нет; у огнемётных ботов это весь видимый выстрел",
            );
        }
        if (problem.contains("урона нет") || problem.contains("не нанёс урона"))
            && self.target == TargetKind::Vehicle
            && self
                .shooter
                .damage
                .iter()
                .all(|(_, kind)| kind == "Shock" || kind == "Electric" || kind == "Flame")
        {
            return Some(
                "так в оригинале: технику бьёт посетитель sub_585100 — только первая запись урона (basic_damage), в ОЗ; у этих стрелков basic_damage = none, а additional (шок/электричество/огонь, слот 2) технике ничего не делает",
            );
        }
        None
    }

    /// Нарушения, не покрытые [`Self::known_open`] — их полигон считает красными.
    #[must_use]
    pub fn failures(&self) -> Vec<String> {
        self.problems()
            .into_iter()
            .filter(|problem| self.known_open(problem).is_none())
            .collect()
    }

    #[must_use]
    pub fn title(&self) -> String {
        format!(
            "{} ({}) / {} / {} / {} {:.1}",
            self.shooter.sys_name,
            self.shooter.name,
            self.state.label(),
            self.target.label(),
            self.distance_label,
            self.actual
        )
    }
}

/// `Strike(12->10) + Shock(30->28)` → `[("Strike", 10), ("Shock", 28)]`.
fn parse_damage(line: &str) -> Vec<(String, i32)> {
    let mut out = Vec::new();
    let body = line.trim_start_matches("dmg [");
    for part in body.split('+') {
        let part = part.trim();
        let Some((kind, rest)) = part.split_once('(') else {
            continue;
        };
        let Some(after) = rest.split("->").nth(1).and_then(|value| {
            value
                .trim_end_matches(|c: char| !c.is_ascii_digit())
                .parse()
                .ok()
        }) else {
            continue;
        };
        if kind != "None" {
            out.push((kind.to_owned(), after));
        }
    }
    out
}

fn json_str(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_list<'a>(items: impl IntoIterator<Item = &'a String>) -> String {
    let parts: Vec<String> = items.into_iter().map(|item| json_str(item)).collect();
    format!("[{}]", parts.join(","))
}

/// Записать `cases.json`, `report.md`, `report.html` в `dir`.
pub fn write(dir: &std::path::Path, level: &str, seconds: f32, cases: &[Case]) {
    std::fs::create_dir_all(dir).expect("каталог отчёта");
    let mut json = String::from("[\n");
    for (i, case) in cases.iter().enumerate() {
        let s = case.summary();
        let damage: Vec<String> = s
            .damage_by_kind
            .iter()
            .map(|(kind, amount)| format!("{}:{amount}", json_str(kind)))
            .collect();
        let _ = write!(
            json,
            "{{\"shooter\":{},\"state\":{},\"target\":{},\"distance\":{},\"actual\":{:.2},\"door\":{},\
             \"setup_error\":{},\"shots\":{},\"started\":{},\"bullets\":{},\"landed\":{},\"accuracy_mean\":{:.1},\
             \"hp_lost\":{},\"mp_lost\":{},\"accuracy_lost\":{:.1},\"deaths\":{},\"damage\":{{{}}},\"mp_spent_mean\":{:.1},\"rounds_spent\":{},\
             \"flight_mean\":{},\"effects\":{},\"sounds\":{},\"clips\":{},\"refusals\":{},\"damage_lines\":{},\
             \"reference\":{},\"snapshot\":{},\"problems\":{}}}{}\n",
            json_str(&case.shooter.sys_name),
            json_str(case.state.label()),
            json_str(case.target.label()),
            json_str(case.distance_label),
            case.actual,
            json_str(&format!("{:?}", case.door)),
            case.setup_error.as_deref().map_or("null".to_owned(), json_str),
            s.shots,
            s.started,
            s.bullets,
            s.landed,
            s.accuracy_mean,
            s.hp_lost,
            s.mp_lost,
            s.accuracy_lost,
            s.deaths,
            damage.join(","),
            s.mp_spent_mean,
            s.rounds_spent,
            s.flight_mean.map_or("null".to_owned(), |f| format!("{f:.2}")),
            json_list(&s.effects),
            json_list(&s.sounds),
            json_list(&s.clips),
            json_list(&s.refusals),
            s.damage_lines,
            case.reference.as_deref().map_or("null".to_owned(), json_str),
            case.snapshot.as_deref().map_or("null".to_owned(), json_str),
            json_list(&case.problems()),
            if i + 1 < cases.len() { "," } else { "" },
        );
    }
    json.push_str("]\n");
    std::fs::write(dir.join("cases.json"), json).expect("cases.json");

    let bad = cases
        .iter()
        .filter(|case| !case.failures().is_empty())
        .count();
    let open = cases
        .iter()
        .filter(|case| case.failures().is_empty() && !case.problems().is_empty())
        .count();
    let mut md = format!(
        "# Полигон: {} случаев на `{level}` за {seconds:.0} с, с нарушениями — {bad}, с известными открытыми — {open}\n\n\
         | стрелок | состояние | цель | дистанция | выстр./нач. | попад./пуль | точн. % | −ОЗ | −ОД цели | −точн. цели | урон по видам | ОД/выстр. | полёт с | звуки | эффекты | клипы | отказы | нарушения |\n\
         |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
        cases.len()
    );
    for case in cases {
        let s = case.summary();
        let damage: Vec<String> = s
            .damage_by_kind
            .iter()
            .map(|(kind, amount)| format!("{kind} {amount}"))
            .collect();
        let problems: Vec<String> = case
            .problems()
            .into_iter()
            .map(|problem| match case.known_open(&problem) {
                Some(reason) => format!("{problem} ({reason})"),
                None => format!("**{problem}**"),
            })
            .collect();
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} {:.1} | {}/{} | {}/{} | {:.0} | {} | {} | {:.0} | {} | {:.1} | {} | {} | {} | {} | {} | {} |",
            case.shooter.sys_name,
            case.state.label(),
            case.target.label(),
            case.distance_label,
            case.actual,
            s.shots,
            s.started,
            s.landed,
            s.bullets,
            s.accuracy_mean,
            s.hp_lost,
            s.mp_lost,
            s.accuracy_lost,
            damage.join(", "),
            s.mp_spent_mean,
            s.flight_mean.map_or("-".to_owned(), |f| format!("{f:.2}")),
            s.sounds.len(),
            s.effects.iter().cloned().collect::<Vec<_>>().join(" "),
            s.clips.iter().cloned().collect::<Vec<_>>().join(" "),
            case.setup_error
                .clone()
                .into_iter()
                .chain(s.refusals.iter().cloned())
                .collect::<Vec<_>>()
                .join("; "),
            if problems.is_empty() { "—".to_owned() } else { problems.join("; ") },
        );
    }
    std::fs::write(dir.join("report.md"), &md).expect("report.md");

    let mut html = String::from(
        "<!doctype html><meta charset=utf-8><title>Полигон</title>\
         <style>body{font:13px sans-serif}table{border-collapse:collapse}td,th{border:1px solid #ccc;padding:2px 4px}\
         tr.bad{background:#fdd}</style>",
    );
    let header = md.lines().next().unwrap_or_default();
    let _ = write!(html, "<h2>{}</h2><table>", header.trim_start_matches("# "));
    for line in md.lines().skip(2) {
        if line.starts_with("|---") || !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let bad_row = line.contains("**");
        let _ = write!(html, "<tr{}>", if bad_row { " class=bad" } else { "" });
        for cell in cells {
            let _ = write!(html, "<td>{}</td>", cell.replace("**", ""));
        }
        html.push_str("</tr>");
    }
    html.push_str("</table>");
    std::fs::write(dir.join("report.html"), html).expect("report.html");
}
