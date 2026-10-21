//! Сторожок хода: если ход ИИ/мирных (или ход игрока с запертым активностью вводом) не продвигается, в лог идёт одна строка `kdr STALL` с полным снимком причины.
//!
//! Владелец не умеет ловить зависание сам; следующий лог обязан показать, кто держит ход. Это диагностика порта, не поведение оригинала: ход не обрывается и не подгоняется.

use crate::level::scene::*;
use std::hash::{Hash, Hasher};

/// Разрыв между двумя наблюдениями, после которого счёт застоя начинается заново: кадры не шли (меню, фон, пауза), и это не зависание хода.
const OBSERVATION_GAP_SECONDS: f64 = 1.0;

/// Счётчик застоя: «подпись прогресса» не менялась столько-то секунд реального времени.
#[derive(Debug, Default)]
pub(in crate::level::scene) struct StallWatch {
    signature: Option<u64>,
    last_seen: f64,
    last_change: f64,
    last_report: Option<f64>,
}

impl StallWatch {
    /// Одно наблюдение. `signature` — `None`, когда сторожить нечего (ход игрока); `Some(Some(s))` не бывает, поэтому подпись отдельным аргументом.
    /// Возвращает, сколько секунд ход стоит, когда пора печатать строку.
    pub(in crate::level::scene) fn observe(
        &mut self,
        now: f64,
        signature: Option<u64>,
    ) -> Option<f64> {
        let Some(signature) = signature else {
            *self = Self::default();
            return None;
        };
        let gap = now - self.last_seen;
        self.last_seen = now;
        if self.signature != Some(signature) || gap > OBSERVATION_GAP_SECONDS {
            self.signature = Some(signature);
            self.last_change = now;
            self.last_report = None;
            return None;
        }
        let stalled = now - self.last_change;
        let limits = &crate::core::tuning::tuning().stall_log;
        if stalled < limits.after_seconds {
            return None;
        }
        if self
            .last_report
            .is_some_and(|reported| now - reported < limits.repeat_seconds)
        {
            return None;
        }
        self.last_report = Some(now);
        Some(stalled)
    }
}

impl GameScene {
    /// Подпись прогресса хода не-игрока: всё, что двигается, пока ход живой. `None` на ходу игрока и до первого хода.
    fn turn_progress_signature(&self) -> Option<u64> {
        let side = self.turn.current_side()?;
        // Ход игрока сторожится, только пока его ввод заперт активностью без сценария и окна: у такого застоя нет хозяина-ИИ, и без строки в логе не узнать, что держит (plaza_1 ВЗ после сцены `armada`: ввод заперт до сейва/лоада).
        if side == turn::Side::Player
            && !(self.activity_in_flight()
                && self.say.window.is_none()
                && crate::logic::pol::runtime::peek(|campaign| campaign.queue().is_empty())
                    .unwrap_or(true))
        {
            return None;
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.turn.counter.hash(&mut hasher);
        self.turn.ring.current_side_code().hash(&mut hasher);
        self.turn
            .ring
            .current_progress()
            .map(f32::to_bits)
            .hash(&mut hasher);
        for active in &self.movement.active {
            (active.index, active.body.hexes_traveled()).hash(&mut hasher);
        }
        self.turn
            .active_rotation
            .as_ref()
            .map(|rotation| rotation.index)
            .hash(&mut hasher);
        self.inflight
            .shot
            .as_ref()
            .map(|shot| shot.activity.shooter)
            .hash(&mut hasher);
        for throw in &self.inflight.throws {
            throw.thrower.hash(&mut hasher);
        }
        crate::logic::pol::runtime::peek(|campaign| campaign.queue().len())
            .unwrap_or(0)
            .hash(&mut hasher);
        self.say.window.is_some().hash(&mut hasher);
        self.ui
            .forms
            .hidden_movement_form_active()
            .hash(&mut hasher);
        Some(hasher.finish())
    }

    /// Раз за кадр уровня: следит за ходом не-игрока и при застое печатает `STALL`. Возвращает напечатанную строку (для теста).
    pub(in crate::level::scene) fn watch_non_player_turn(&mut self, now: f64) -> Option<String> {
        let signature = self.turn_progress_signature();
        let stalled = self.turn.stall.observe(now, signature)?;
        let line = format!(
            "kdrport STALL: {:?} turn #{} has not advanced for {stalled:.0}s (real time) at {:.0}% | {}",
            self.turn.current_side(),
            self.turn.counter,
            self.turn.ring.current_progress().unwrap_or(0.0) * 100.0,
            self.stall_snapshot(),
        );
        eprintln!("{line}");
        Some(line)
    }

    /// Снимок причины: кто держит ход, что играет, что лежит в очереди актов, какие окна и занавес. Один и тот же для сторожка и для страховки кадров ([`AiWorld::diagnostic_snapshot`]).
    pub(in crate::level::scene) fn stall_snapshot(&self) -> String {
        let ring_report = self.turn.ring.current_stall_report();
        let holders = self.holder_report();
        let mut flights: Vec<String> = Vec::new();
        for active in &self.movement.active {
            flights.push(format!(
                "walk #{} ({} hexes done, camera_follows={}, interruptible={})",
                active.index,
                active.body.hexes_traveled(),
                active.camera_follows,
                active.interruptible,
            ));
        }
        if let Some(rotation) = &self.turn.active_rotation {
            flights.push(format!(
                "turn #{} (camera_follows={})",
                rotation.index, rotation.camera_follows
            ));
        }
        if let Some(shot) = &self.inflight.shot {
            flights.push(format!(
                "shot by #{} (watched={})",
                shot.activity.shooter,
                shot.watched.is_some()
            ));
        }
        for throw in &self.inflight.throws {
            flights.push(format!(
                "grenade thrown by #{} (detonate_at={:?}, clock={:.2})",
                throw.thrower, throw.detonate_at, self.world.clock_seconds
            ));
        }
        // Объекты слежения камеры держат ввод так же, как сами активности ([`Self::activity_in_flight`]).
        for take in &self.rig.takes {
            flights.push(format!(
                "camera take of #{} on #{}",
                take.owner(),
                take.target()
            ));
        }
        for take in &self.rig.damage_takes {
            flights.push(format!("damage take of #{}", take.owner()));
        }
        if self.first_phrase_holds(None) {
            flights.push("first phrase holds".to_owned());
        }
        let flights = if flights.is_empty() {
            "none".to_owned()
        } else {
            flights.join(", ")
        };
        let (campaign_busy, queue) = crate::logic::pol::runtime::peek(|campaign| {
            (!campaign.queue().is_empty(), campaign.queue().describe())
        })
        .unwrap_or((false, "no campaign".to_owned()));
        format!(
            "{ring_report} | holders: {holders} | in flight: {flights} (activity_in_flight={}, owner={:?}) \
             | campaign_busy={campaign_busy} (ring is NOT ticked while true), queue: {queue} \
             | windows: say={} screen={:?} options_menu={} movie={} game_ended={} talk_hold={} door_use={} \
             exit_q={} recruit_q={} bring_q={} dismiss_q={} implant_q={} \
             | curtain: {}",
            self.activity_in_flight(),
            self.activity_owner(),
            self.say.window.is_some(),
            self.ui.screens.current(),
            self.shell.options.is_some(),
            self.shell.movie.is_some(),
            self.shell.game_ended.is_some(),
            self.world.talk_hold,
            self.door_use_in_flight(),
            self.questions.exit.is_some(),
            self.questions.recruit.is_some(),
            self.questions.bring.is_some(),
            self.questions.dismiss.is_some(),
            self.questions.implant.is_some(),
            self.ui
                .forms
                .describe(self.world.clock_seconds, self.ui.screens),
        )
    }

    /// Тела, всё ещё державшие ход, глазами сцены: имя, место, очки хода и играет ли у них активность.
    fn holder_report(&self) -> String {
        let side_code = self.turn.ring.current_side_code();
        let mut rows: Vec<String> = Vec::new();
        for (index, _) in
            self.world
                .entities
                .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
        {
            let Some(placement) = self.try_body(index) else {
                continue;
            };
            if !self.activity_of_body(index) {
                continue;
            }
            rows.push(format!(
                "#{index} {:?} at ({:.1},{:.1}) mp={:?} activity=playing",
                placement.sys_name,
                placement.position[0],
                placement.position[1],
                placement.current_mp
            ));
        }
        if rows.is_empty() {
            rows.push(format!(
                "no walk/turn/shot/grenade is playing for side {side_code:?}, so the bodies in `holding` wait for a node decision or event (not for an animation)"
            ));
        }
        rows.join("; ")
    }
}
