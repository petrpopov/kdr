//! YOLO «статистика игры»: сколько врагов убил отряд игрока и сколько заданий закрыто — за всю
//! партию, а не за карту ({ОТСТ решение владельца}: у оригинала такого счёта нет; показывает его
//! оверлей `crate::level::scene` по клавише, ключ `port.yolo.game_stats`).
//!
//! # Что считается убийством отряда
//!
//! Тот же признак, по которому движок сам решает «это убил игрок»: сторона убийцы — `4`.
//! {ДИЗ} `0x5D019C: cmp eax, 4` (`sub_5D0020`, сигнал `on_kill` кампании) и `0x5267AD: cmp eax,
//! 4` (`sub_526770`, опыт за убийство); у порта — `turn::side_of_team(команда убийцы) ==
//! Side::Player`, как у опыта и `on_kill`. Поэтому в счёт идут бойцы отряда, вступившие напарники и
//! взломанная техника отряда; смерти от чужих (полиция против синдиката, взрыв без хозяина,
//! скриптовый `die(X)`) — нет: строкой «убили другие» блок перегружать не стали, счёт — про отряд.
//!
//! # Что считается заданием
//!
//! Квест кампании ([`crate::logic::pol::quest`]), чьи акты пишут или стирают запись журнала
//! (`addrec`/`eraserec`) — то есть задание, которое игрок видит в журнале. Служебные квесты
//! (вербовка `add_*`, `job_join`, приказы дронам, отправка на миссию офицером) журнала не
//! касаются и не считаются ({ДАН} 103 из 184 квестов ремастера 2.04 трогают журнал). Успех —
//! переход в `Completed`, провал — в `Failed` ({ДИЗ} таблица переходов `0x709E48`).
//!
//! # Где живёт
//!
//! Память процесса (как [`crate::logic::hero_records`]): переходы между картами её не трогают,
//! новая игра обнуляет, сейв порта несёт кусок [`crate::logic::saves::SaveData::game_stats`].
//! Сейв без куска (старый сейв порта, импорт `.sav` оригинала) — нули. Считается всегда,
//! независимо от ключа: включив показ посреди игры, игрок видит всю партию.

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// Вид убитого тела.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VictimKind {
    /// Человек: строка `people.txt` или торговец.
    Human,
    /// Строка `tech.txt` с `type = robot`.
    Robot,
    /// Строка `tech.txt` с `type = tech` (и неизвестным видом).
    Vehicle,
}

/// Что известно об убитом в момент смерти.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Victim {
    /// Фракция тела — подкоманда (`subteam` строки `ai.txt`, ключ `alignment.txt`); у тела без
    /// подкоманды — его сторона (`enemy`, `civilian`); пусто — без фракции. Ключ разбивки.
    pub team: String,
    /// Отображаемое имя фракции (столбец `name` `alignment.txt`); пусто — показывается `team`.
    pub faction_name: String,
    /// `sys_name` строки расстановки — ключ разбивки по персонажам.
    pub sys_name: String,
    /// Отображаемое имя тела (локаль).
    pub shown_name: String,
    pub kind: VictimKind,
    /// Именной персонаж: `people.txt` `type` = `hero`/`antihero` или торговец.
    pub named: bool,
}

/// Одна строка разбивки: что показать и сколько.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    /// Отображаемое имя на момент последнего убийства.
    pub name: String,
    /// Именной персонаж (показывается без «x1»; знака «×» в шрифтах игры нет — кодировка 1251).
    #[serde(default)]
    pub named: bool,
    pub count: u32,
}

/// Счёт за партию.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameStats {
    /// Всего убито отрядом.
    #[serde(default)]
    pub kills: u32,
    /// По фракциям: ключ — подкоманда тела (или сторона, если подкоманды нет).
    #[serde(default)]
    pub by_faction: BTreeMap<String, Tally>,
    /// Люди.
    #[serde(default)]
    pub humans: u32,
    /// Роботы (`tech.txt`, `type = robot`).
    #[serde(default)]
    pub robots: u32,
    /// Техника (`tech.txt`, `type = tech`).
    #[serde(default)]
    pub vehicles: u32,
    /// По персонажам: ключ — `sys_name` строки расстановки.
    #[serde(default)]
    pub by_character: BTreeMap<String, Tally>,
    /// Задания журнала, закрытые успешно.
    #[serde(default)]
    pub quests_completed: u32,
    /// Задания журнала, проваленные.
    #[serde(default)]
    pub quests_failed: u32,
}

/// Сколько строк показывать в разбивке по фракциям и по персонажам; остальное — строкой «ещё …».
pub const LIST_LIMIT: usize = 8;

impl GameStats {
    /// Отряд убил `victim`.
    pub fn record_kill(&mut self, victim: &Victim) {
        self.kills += 1;
        let faction = self.by_faction.entry(victim.team.clone()).or_default();
        faction.count += 1;
        faction.name = if victim.faction_name.trim().is_empty() {
            if victim.team.is_empty() {
                "без фракции".to_owned()
            } else {
                victim.team.clone()
            }
        } else {
            victim.faction_name.clone()
        };
        match victim.kind {
            VictimKind::Human => self.humans += 1,
            VictimKind::Robot => self.robots += 1,
            VictimKind::Vehicle => self.vehicles += 1,
        }
        let character = self
            .by_character
            .entry(victim.sys_name.clone())
            .or_default();
        character.count += 1;
        character.named = victim.named;
        character.name = if victim.shown_name.trim().is_empty() {
            victim.sys_name.clone()
        } else {
            victim.shown_name.clone()
        };
    }

    /// Задание журнала закрыто: `success` — успехом, иначе провалом.
    pub fn record_quest(&mut self, success: bool) {
        if success {
            self.quests_completed += 1;
        } else {
            self.quests_failed += 1;
        }
    }

    /// Значение по имени для проверок харнесса: `kills`, `humans`, `robots`, `vehicles`,
    /// `quests_completed`, `quests_failed`, `faction:<команда>`, `who:<sys_name>`.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<u32> {
        if let Some(team) = name.strip_prefix("faction:") {
            return Some(self.by_faction.get(team).map_or(0, |tally| tally.count));
        }
        if let Some(who) = name.strip_prefix("who:") {
            return Some(self.by_character.get(who).map_or(0, |tally| tally.count));
        }
        Some(match name {
            "kills" => self.kills,
            "humans" => self.humans,
            "robots" => self.robots,
            "vehicles" => self.vehicles,
            "quests_completed" => self.quests_completed,
            "quests_failed" => self.quests_failed,
            _ => return None,
        })
    }

    /// Строки блока статистики сверху вниз (без строки кадров).
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!("Убито отрядом: {}", self.kills)];
        if self.kills > 0 {
            out.push("По фракциям:".to_owned());
            push_tallies(&mut out, self.by_faction.values(), |tally| {
                format!("{} {}", tally.name, tally.count)
            });
            out.push("По видам:".to_owned());
            for (title, count) in [
                ("люди", self.humans),
                ("роботы", self.robots),
                ("техника", self.vehicles),
            ] {
                if count > 0 {
                    out.push(format!("  {title} {count}"));
                }
            }
            out.push("По персонажам:".to_owned());
            push_tallies(&mut out, self.by_character.values(), |tally| {
                if tally.named && tally.count == 1 {
                    tally.name.clone()
                } else {
                    format!("{} x{}", tally.name, tally.count)
                }
            });
        }
        out.push(format!("Заданий выполнено: {}", self.quests_completed));
        if self.quests_failed > 0 {
            out.push(format!("Заданий провалено: {}", self.quests_failed));
        }
        out
    }
}

/// Разбивка по убыванию счёта (равные — по имени), не больше [`LIST_LIMIT`] строк, остаток одной строкой.
fn push_tallies<'a>(
    out: &mut Vec<String>,
    tallies: impl Iterator<Item = &'a Tally>,
    line: impl Fn(&Tally) -> String,
) {
    let mut sorted: Vec<&Tally> = tallies.collect();
    sorted.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    for tally in sorted.iter().take(LIST_LIMIT) {
        out.push(format!("  {}", line(tally)));
    }
    if sorted.len() > LIST_LIMIT {
        let rest: u32 = sorted[LIST_LIMIT..].iter().map(|tally| tally.count).sum();
        out.push(format!("  ещё {}: {rest}", sorted.len() - LIST_LIMIT));
    }
}

thread_local! {
    static STATS: RefCell<GameStats> = RefCell::new(GameStats::default());
}

/// Работа со счётом партии.
///
/// # Panics
/// При реентерабельном вызове (замыкание зовёт `with` снова). Таких нет.
pub fn with<R>(body: impl FnOnce(&mut GameStats) -> R) -> R {
    STATS.with(|cell| body(&mut cell.borrow_mut()))
}

/// Копия счёта — для сейва и показа.
#[must_use]
pub fn snapshot() -> GameStats {
    with(|stats| stats.clone())
}

/// Поставить счёт из сейва целиком (`None` — сейв без куска: нули).
pub fn replace(saved: Option<&GameStats>) {
    with(|stats| *stats = saved.cloned().unwrap_or_default());
}

/// Новая игра: счёт с нуля.
pub fn reset_for_new_game() {
    with(|stats| *stats = GameStats::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn victim(team: &str, sys_name: &str, kind: VictimKind, named: bool) -> Victim {
        Victim {
            team: team.to_owned(),
            faction_name: match team {
                "syndicate" => "Синдикат".to_owned(),
                "police" => "Полиция".to_owned(),
                _ => String::new(),
            },
            sys_name: sys_name.to_owned(),
            shown_name: match sys_name {
                "cop" => "Полицейский".to_owned(),
                "motty" => "Мотти".to_owned(),
                _ => String::new(),
            },
            kind,
            named,
        }
    }

    #[test]
    fn a_kill_lands_in_every_breakdown() {
        let mut stats = GameStats::default();
        stats.record_kill(&victim("police", "cop", VictimKind::Human, false));
        stats.record_kill(&victim("police", "cop", VictimKind::Human, false));
        stats.record_kill(&victim("syndicate", "motty", VictimKind::Human, true));
        stats.record_kill(&victim("syndicate", "spider", VictimKind::Robot, false));
        stats.record_kill(&victim("", "bus", VictimKind::Vehicle, false));
        assert_eq!(stats.kills, 5);
        assert_eq!(stats.value("faction:police"), Some(2));
        assert_eq!(stats.value("faction:syndicate"), Some(2));
        assert_eq!(stats.value("faction:"), Some(1));
        assert_eq!(
            (stats.humans, stats.robots, stats.vehicles),
            (3, 1, 1),
            "люди, роботы, техника"
        );
        assert_eq!(stats.value("who:cop"), Some(2));
        let lines = stats.lines();
        assert!(lines.contains(&"  Полицейский x2".to_owned()), "{lines:?}");
        assert!(
            lines.contains(&"  Мотти".to_owned()),
            "именной без x1: {lines:?}"
        );
        assert!(lines.contains(&"  Полиция 2".to_owned()), "{lines:?}");
        assert!(lines.contains(&"  без фракции 1".to_owned()), "{lines:?}");
        assert!(
            lines.contains(&"  spider x1".to_owned()),
            "без имени — sys_name: {lines:?}"
        );
    }

    #[test]
    fn quests_count_success_and_failure_apart() {
        let mut stats = GameStats::default();
        stats.record_quest(true);
        stats.record_quest(true);
        stats.record_quest(false);
        assert_eq!(stats.value("quests_completed"), Some(2));
        assert_eq!(stats.value("quests_failed"), Some(1));
        let lines = stats.lines();
        assert!(lines.contains(&"Заданий выполнено: 2".to_owned()));
        assert!(lines.contains(&"Заданий провалено: 1".to_owned()));
        // Без провалов строки провалов нет, без убийств — разбивок нет.
        let clean = GameStats {
            quests_completed: 1,
            ..GameStats::default()
        };
        assert_eq!(clean.lines(), ["Убито отрядом: 0", "Заданий выполнено: 1"]);
    }

    #[test]
    fn long_lists_are_cut_with_a_remainder_line() {
        let mut stats = GameStats::default();
        for index in 0..(LIST_LIMIT + 3) {
            stats.record_kill(&victim(
                &format!("team{index:02}"),
                "x",
                VictimKind::Human,
                false,
            ));
        }
        let lines = stats.lines();
        assert!(lines.contains(&"  ещё 3: 3".to_owned()), "{lines:?}");
    }

    #[test]
    fn the_stats_survive_a_save_and_an_old_save_reads_as_zero() {
        let mut stats = GameStats::default();
        stats.record_kill(&victim("police", "cop", VictimKind::Human, false));
        stats.record_quest(false);
        let json = serde_json::to_string(&stats).unwrap();
        let back: GameStats = serde_json::from_str(&json).unwrap();
        assert_eq!(back, stats);
        // Кусок без новых полей (будущие сейвы с меньшим составом) — нули, не ошибка.
        let sparse: GameStats = serde_json::from_str("{\"kills\": 4}").unwrap();
        assert_eq!(sparse.kills, 4);
        assert_eq!(sparse.quests_completed, 0);
        // Сейв без куска вовсе — нули; новая игра — нули.
        with(|live| live.kills = 7);
        replace(None);
        assert_eq!(snapshot(), GameStats::default());
        replace(Some(&stats));
        assert_eq!(snapshot(), stats);
        reset_for_new_game();
        assert_eq!(snapshot(), GameStats::default());
    }
}
