//! YOLO: счётчик кадров и статистика партии поверх игры ({ОТСТ решение владельца}, у оригинала
//! такого нет).
//!
//! Обе вещи показываются одним блоком полупрозрачного белого текста, прижатым к правому краю
//! кадра и выровненным по вертикали на середину; сверху строка кадров, ниже — счёт
//! [`crate::logic::game_stats`]. Каждую включает своя клавиша (действия `fps_overlay`, `stats_overlay`
//! реестра [`options::keymap`]) и своя галка YOLO ([`crate::core::config::YOLO_FPS_COUNTER_KEY`],
//! [`crate::core::config::YOLO_GAME_STATS_KEY`]); выключенный YOLO — клавиши мертвы и блока нет.
//! «Показан ли» помнят служебные ключи [`crate::core::config::FPS_SHOWN_KEY`] и
//! [`crate::core::config::STATS_SHOWN_KEY`] общего `port.cfg`. Блок — только квады текста в
//! интерфейсном кадре: мышь он не ловит, щелчки идут сквозь него.
use crate::level::scene::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Гарнитура: та же, что у консоли (`msg_b`), без неё — подписи над головами (`tip`).
const FONT: &str = "msg_b";
/// Отступ от правого края, логические пиксели (масштаб интерфейса уже учтён холстом).
const MARGIN: i32 = 8;
/// Белый с прозрачностью: читается поверх сцены и не закрывает её.
const TEXT_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 0.7];
/// Тень под текстом.
const SHADOW_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 0.6];

/// Счётчик кадров: число кадров за последние полсекунды.
#[derive(Debug, Default)]
struct FpsMeter {
    window_start: Option<Instant>,
    frames: u32,
    value: Option<f32>,
}

impl FpsMeter {
    fn frame(&mut self, now: Instant) {
        let Some(start) = self.window_start else {
            self.window_start = Some(now);
            self.frames = 0;
            return;
        };
        self.frames += 1;
        let elapsed = now.saturating_duration_since(start);
        // Как часто обновлять число: параметр порта `overlay.fps_period_ms` ([`crate::core::tuning`]); чаще — цифры мельтешат.
        let period = Duration::from_millis(u64::from(
            crate::core::tuning::tuning().overlay.fps_period_ms,
        ));
        if elapsed >= period {
            self.value = Some(self.frames as f32 / elapsed.as_secs_f32());
            self.window_start = Some(now);
            self.frames = 0;
        }
    }
}

/// Состояние блока на сцене.
#[derive(Debug, Default)]
pub(in crate::level::scene) struct StatsOverlay {
    /// Строка кадров показана (клавишей; при выключенной галке YOLO не рисуется).
    pub(in crate::level::scene) fps_shown: bool,
    /// Статистика партии показана.
    pub(in crate::level::scene) stats_shown: bool,
    fps: FpsMeter,
    /// Столбец `type` `tech.txt` по `sys_name` — роботы отдельно от техники; читается при первой гибели машины.
    tech_kinds: Option<HashMap<String, crate::logic::people::TechKind>>,
}

impl StatsOverlay {
    /// Состояние «показано» — из реестра настроек (переживает перезапуск).
    pub(in crate::level::scene) fn from_registry() -> Self {
        Self {
            fps_shown: crate::core::config::registry_flag(crate::core::config::FPS_SHOWN_KEY),
            stats_shown: crate::core::config::registry_flag(crate::core::config::STATS_SHOWN_KEY),
            ..Self::default()
        }
    }

    fn fps_visible(&self) -> bool {
        self.fps_shown && crate::core::yolo::flag(crate::core::config::YOLO_FPS_COUNTER_KEY)
    }

    fn stats_visible(&self) -> bool {
        self.stats_shown && crate::core::yolo::flag(crate::core::config::YOLO_GAME_STATS_KEY)
    }
}

/// Записать «показано» в реестр: файл пишет выход из игры, как прочие настройки.
fn remember_shown(key: &str, shown: bool) {
    crate::core::config::registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_int(key, i64::from(shown));
}

impl GameScene {
    /// Клавиши блока: `fps_overlay` и `stats_overlay`. Работают под любым окном и на ходу компьютера (блок ничего в игре не меняет), но только при своей галке YOLO. `true` — клавиша съедена.
    pub(in crate::level::scene) fn stats_overlay_key(&mut self, code: KeyCode) -> bool {
        // Обе клавиши без Ctrl: с Ctrl та же буква уходит отладочным действиям (`P` — «управлять любым»).
        if self.input.held_keys.ctrl {
            return false;
        }
        if self.input.keymap.is(code, "fps_overlay")
            && crate::core::yolo::flag(crate::core::config::YOLO_FPS_COUNTER_KEY)
        {
            let shown = !self.ui.stats.fps_shown;
            self.ui.stats.fps_shown = shown;
            remember_shown(crate::core::config::FPS_SHOWN_KEY, shown);
            return true;
        }
        if self.input.keymap.is(code, "stats_overlay")
            && crate::core::yolo::flag(crate::core::config::YOLO_GAME_STATS_KEY)
        {
            let shown = !self.ui.stats.stats_shown;
            self.ui.stats.stats_shown = shown;
            remember_shown(crate::core::config::STATS_SHOWN_KEY, shown);
            return true;
        }
        false
    }

    /// Кадр нарисован: считает кадры для строки FPS.
    pub(in crate::level::scene) fn count_frame_for_fps(&mut self) {
        self.ui.stats.fps.frame(Instant::now());
    }

    /// Строки блока сверху вниз; пусто — блока нет.
    #[must_use]
    pub(in crate::level::scene) fn stats_overlay_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.ui.stats.fps_visible() {
            lines.push(match self.ui.stats.fps.value {
                Some(fps) => format!("FPS: {fps:.0}"),
                None => "FPS: …".to_owned(),
            });
        }
        if self.ui.stats.stats_visible() {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.extend(crate::logic::game_stats::snapshot().lines());
            // «Полицейские истории»: доверие, служба, престиж — счётчики скрипта `a_system.act`; у игр без них блока нет.
            let standing = self.police_standing_lines();
            if !standing.is_empty() {
                lines.push(String::new());
                lines.extend(standing);
            }
        }
        lines
    }

    /// Догрузить гарнитуру блока, пока построитель кадра не занял ресурсы.
    pub(in crate::level::scene) fn prepare_stats_overlay(&mut self) {
        if self.ui.stats.fps_visible() || self.ui.stats.stats_visible() {
            self.ensure_font(FONT);
            self.ensure_font(crate::level::banners::FONT);
        }
    }

    /// Блок поверх интерфейса: прижат к правому краю, по вертикали — на середину кадра.
    pub(in crate::level::scene) fn draw_stats_overlay(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        width: i32,
        height: i32,
        clip: crate::level::ui::Rect,
    ) {
        let lines = self.stats_overlay_lines();
        if lines.is_empty() || width <= 0 || height <= 0 {
            return;
        }
        let (font_name, face) = match self.ui.resources.font(FONT) {
            Some(face) => (FONT, face),
            None => match self.ui.resources.font(crate::level::banners::FONT) {
                Some(face) => (crate::level::banners::FONT, face),
                None => return,
            },
        };
        let line_height = (face.font.line_height as i32).max(1);
        let block_width = lines
            .iter()
            .map(|line| face.font.measure(line))
            .max()
            .unwrap_or(0);
        let x = (width - MARGIN - block_width).max(0);
        let top = ((height - line_height * lines.len() as i32) / 2).max(0);
        for (index, line) in lines.iter().enumerate() {
            let y = top + line_height * index as i32;
            // Тёмная тень на пиксель ниже и правее: белый текст читается и на светлых стенах.
            builder.line(font_name, line, x + 1, y + 1, SHADOW_COLOR, clip);
            builder.line(font_name, line, x, y, TEXT_COLOR, clip);
        }
    }

    /// Счёт партии: тело `victim` погибло от `killer`. Считается, только если убийца — сторона игрока (`turn::Side::Player`, тот же признак, что у опыта за убийство `{ДИЗ 0x5267AD: cmp eax, 4}` и `on_kill` `{ДИЗ 0x5D019C}`), а жертва — нет (свои потери «убитым противником» не считаются).
    pub(in crate::level::scene) fn record_kill_for_stats(
        &mut self,
        victim: usize,
        killer: Option<usize>,
    ) {
        let player_side = |placement: &crate::logic::placement::PopulationPlacement| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
        };
        let Some(killer) = killer else {
            return;
        };
        let Some(killer_body) = self.try_body(killer) else {
            return;
        };
        if killer_body.sys_name.is_empty() || !player_side(killer_body) {
            return;
        }
        let Some(body) = self.try_body(victim) else {
            return;
        };
        if player_side(body) {
            return;
        }
        let kind = match body.section {
            crate::logic::spawn::Section::People | crate::logic::spawn::Section::Traders => {
                crate::logic::game_stats::VictimKind::Human
            }
            crate::logic::spawn::Section::Vehicles => {
                let sys_name = body.sys_name.clone();
                match self.tech_kind(&sys_name) {
                    crate::logic::people::TechKind::Robot => {
                        crate::logic::game_stats::VictimKind::Robot
                    }
                    _ => crate::logic::game_stats::VictimKind::Vehicle,
                }
            }
        };
        let Some(body) = self.try_body(victim) else {
            return;
        };
        let named = body.section == crate::logic::spawn::Section::Traders
            || matches!(
                body.role,
                Some(
                    crate::logic::people::PersonRole::Hero
                        | crate::logic::people::PersonRole::Antihero
                )
            );
        // Фракция — подкоманда (`subteam`, ключ `alignment.txt`, как у `EnemyDetector`, [`Self::engine_kill_side`]); у тела без неё — сторона.
        let (team, faction_name) = if body.subteam.is_empty() {
            let side = match body.team.as_str() {
                "civilian" => "мирные жители",
                "enemy" => "враги без фракции",
                _ => "",
            };
            (body.team.clone(), side.to_owned())
        } else {
            let name = self
                .world
                .alignment
                .get(&body.subteam)
                .map(|faction| faction.name.clone())
                .unwrap_or_default();
            (body.subteam.clone(), name)
        };
        let record = crate::logic::game_stats::Victim {
            team,
            faction_name,
            sys_name: body.sys_name.clone(),
            shown_name: self.shown_body_name(victim),
            kind,
            named,
        };
        let total = crate::logic::game_stats::with(|stats| {
            stats.record_kill(&record);
            stats.kills
        });
        // Телеметрия прогона: убийство попало в счёт (проверки харнесса — `stat`).
        self.note_trace(
            "game_stats_kill",
            Some(killer),
            Some(victim),
            format!(
                "team={} kind={:?} who={} total={total}",
                record.team, record.kind, record.sys_name
            ),
        );
    }

    /// Вид машины по `tech.txt` (`robot`/`tech`); таблица читается один раз на сцену.
    fn tech_kind(&mut self, sys_name: &str) -> crate::logic::people::TechKind {
        if self.ui.stats.tech_kinds.is_none() {
            let kinds = match crate::logic::people::PeopleTables::load(&self.level.assets) {
                Ok(tables) => tables
                    .tech
                    .into_iter()
                    .map(|(name, info)| (name, info.kind))
                    .collect(),
                Err(error) => {
                    eprintln!(
                        "kdrport stats: tech.txt не прочитан ({error}): машины пойдут в «технику»"
                    );
                    HashMap::new()
                }
            };
            self.ui.stats.tech_kinds = Some(kinds);
        }
        self.ui
            .stats
            .tech_kinds
            .as_ref()
            .and_then(|kinds| kinds.get(sys_name).copied())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fps_meter_reports_after_half_a_second() {
        let mut meter = FpsMeter::default();
        let start = Instant::now();
        meter.frame(start);
        assert_eq!(meter.value, None);
        for frame in 1..=30 {
            meter.frame(start + Duration::from_millis(frame * 1000 / 60));
        }
        let fps = meter.value.expect("полсекунды прошло");
        assert!((fps - 60.0).abs() < 1.0, "{fps}");
    }
}
