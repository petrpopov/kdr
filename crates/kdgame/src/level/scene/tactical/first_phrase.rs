//! Тактика: «первая фраза» 1.8 — `FirstPhraseDrv` на ходьбе игрока (разбор механизма —
//! [`crate::logic::first_phrase`]).

use crate::level::scene::*;
use crate::logic::first_phrase::TalkLine;

/// Живой `FirstPhraseDrv` одной ходьбы игрока (`sub_4E8150`, объект `0x28` байт).
#[derive(Debug, Clone, PartialEq)]
pub(in crate::level::scene) struct FirstPhraseRun {
    /// `+20`: ходок, чьими глазами смотрит наблюдатель.
    pub(in crate::level::scene) walker: usize,
    /// `+24`: замеченные, ещё не повёрнутые (по номеру тела, как ключ `std::set` оригинала).
    pub(in crate::level::scene) sighted: BTreeSet<usize>,
    /// `+32`: повороты к ходоку в порядке постановки.
    pub(in crate::level::scene) turning: Vec<FirstPhraseTurn>,
    /// `+16`: ходьба кончилась, драйвер держит активность, пока очередь не опустеет.
    pub(in crate::level::scene) holding: bool,
    /// Сколько вошедших гексов уже спрошено (слот 2 спрашивается раз на гекс, `sub_5BBA40`).
    pub(in crate::level::scene) checked_hexes: u32,
}

/// `RotateActivity` NPC лицом к ходоку (`sub_4EF330(тело, 0x82)`: ни бита оплаты `0x1`, ни
/// ограничителей — поворот бесплатен).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::level::scene) struct FirstPhraseTurn {
    /// Поворачивающийся NPC.
    pub(in crate::level::scene) body: usize,
    /// Курс лицом к ходоку, снятый в момент постановки (`sub_4E85E0`: позиции обоих → угол).
    pub(in crate::level::scene) target_facing: f32,
}

impl GameScene {
    /// Включена ли первая фраза: в `random_phrases.txt` есть колонка `first` (пишет только
    /// переводчик 1.8). Механизм есть только у `game.exe` 1.8, поэтому решают данные, а не версия.
    #[must_use]
    pub(in crate::level::scene) fn first_phrase_enabled(&self) -> bool {
        self.say.random_phrases.has_first_column()
    }

    /// Эпизод кампании — номер файла `phrases_<эпизод+1>.txt` (`sub_4FD4B0`).
    fn first_phrase_episode() -> usize {
        let episode = crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode)
            .unwrap_or(0)
            .max(0);
        usize::try_from(episode).unwrap_or(0)
    }

    /// `sub_4FD4B0` (`slot6`): есть ли у имени первая фраза в текущем эпизоде.
    #[must_use]
    pub(in crate::level::scene) fn has_first_phrase(&self, sys_name: &str) -> bool {
        !self
            .say
            .random_phrases
            .first_keys(sys_name, Self::first_phrase_episode())
            .is_empty()
    }

    /// `sub_579EB0` + `sub_579C10`: первая ли встреча с этим именем (имя отмечается сразу).
    /// `None` — механизм выключен данными: ответ NPC прежний (одна болтовня).
    pub(in crate::level::scene) fn first_phrase_meet(&mut self, sys_name: &str) -> Option<bool> {
        if !self.first_phrase_enabled() {
            return None;
        }
        Some(crate::logic::campaign::with(|campaign| {
            campaign.first_phrase_mut().meet(sys_name)
        }))
    }

    /// Ответ NPC, когда скрипт промолчал: у ремастера — болтовня ([`Self::play_random_phrase`]), у
    /// 1.8 — `sub_57D9A0(первая_встреча)`: первая фраза, болтовня или молчание.
    pub(in crate::level::scene) fn answer_talk(
        &mut self,
        speaker: usize,
        sys_name: &str,
        first_meeting: Option<bool>,
    ) {
        let Some(first_meeting) = first_meeting else {
            self.play_random_phrase(speaker, sys_name);
            return;
        };
        let has_first = self.has_first_phrase(sys_name);
        let line = crate::logic::campaign::with(|campaign| {
            campaign
                .first_phrase_mut()
                .line(sys_name, first_meeting, has_first)
        });
        match line {
            TalkLine::Chatter => self.play_random_phrase(speaker, sys_name),
            TalkLine::Silent => eprintln!(
                "kdrport level {}: {sys_name} молчит -- первая встреча, но первая фраза имени уже \
                 сказана (sub_57D9A0)",
                self.level.name
            ),
            TalkLine::First => self.say_first_phrase(speaker, sys_name),
        }
    }

    /// `FirstPhraseManagerImp::slot7` (`sub_4FD9F0`): колонка 5, ячейка режется по `##` и
    /// берётся случайная (`sub_4FCD00`, общий `rand()`); показ — то же окно, что у болтовни
    /// (`sub_542810` ≙ [`Self::show_say_window`]).
    fn say_first_phrase(&mut self, speaker: usize, sys_name: &str) {
        let keys = self
            .say
            .random_phrases
            .first_keys(sys_name, Self::first_phrase_episode())
            .to_vec();
        if keys.is_empty() {
            return;
        }
        let roll = crate::logic::rng::crt_rand_below(u32::try_from(keys.len()).unwrap_or(u32::MAX));
        let key = keys[roll as usize % keys.len()].clone();
        eprintln!(
            "kdrport level {}: первая фраза {sys_name} -> {key} (sub_57D9A0, FirstPhraseManagerImp)",
            self.level.name
        );
        self.show_say_window(
            sys_name,
            &key,
            crate::logic::say::SayOwner::Chatter,
            Some(speaker),
        );
    }

    /// `sub_4E84F0` по всем, кого ходок видит СВОИМИ глазами с живого места: тела, чья первая
    /// фраза есть и не сказана; уже поставленные в очередь пропускаются. По возрастанию номера.
    pub(in crate::level::scene) fn first_phrase_sightings(
        &self,
        walker: usize,
        live_hex: usize,
        live_position: Vec3,
        live_facing_degrees: f32,
    ) -> Vec<usize> {
        let Some(grid) = self.world.sealed_grid.as_ref() else {
            return Vec::new();
        };
        let Some(spectator) = self.live_spectator(walker, live_position, live_facing_degrees)
        else {
            return Vec::new();
        };
        let queued = self
            .movement
            .first_phrase
            .as_ref()
            .filter(|run| run.walker == walker);
        let memory = crate::logic::campaign::peek(|campaign| campaign.first_phrase().clone())
            .unwrap_or_default();
        let mut seen = Vec::new();
        for (other, target) in self.bodies() {
            if other == walker || target.is_gone() {
                continue;
            }
            if queued.is_some_and(|run| {
                run.sighted.contains(&other) || run.turning.iter().any(|turn| turn.body == other)
            }) {
                continue;
            }
            if !memory.should_approach(&target.sys_name, self.has_first_phrase(&target.sys_name)) {
                continue;
            }
            if self.walk_eye_trace_sees(
                &spectator,
                walker,
                live_hex,
                live_position,
                (other, target),
                grid,
            ) {
                seen.push(other);
            }
        }
        seen
    }

    /// Ctor `sub_4E8150` на старте ходьбы игрока: наблюдатель заводится, если слово несёт `0x400`
    /// и данные включают механизм; кого ходок видит уже сейчас — сразу в очередь. `true` —
    /// очередь непуста, и слот 2 откажет в ПЕРВОМ шаге (`sub_5BB8B0`): ходьбы не будет, драйвер
    /// сразу держит активность.
    pub(in crate::level::scene) fn first_phrase_watch_start(
        &mut self,
        walker: usize,
        mask: u32,
    ) -> bool {
        if mask & crate::logic::activity::DRV_FIRST_PHRASE == 0 || !self.first_phrase_enabled() {
            return false;
        }
        let Some(placement) = self.try_body(walker) else {
            return false;
        };
        let (hex, position, facing) = (
            placement.hex,
            Vec3::from_array(placement.position),
            placement.facing_degrees,
        );
        // Прежний драйвер того же ходока гибнет с прежней активностью.
        if self
            .movement
            .first_phrase
            .as_ref()
            .is_some_and(|run| run.walker == walker && !run.holding)
        {
            self.movement.first_phrase = None;
        }
        if self.movement.first_phrase.is_some() {
            // Чужой драйвер ещё держит разговор — у порта один на сцену; новый не заводится.
            return false;
        }
        let seen = self.first_phrase_sightings(walker, hex, position, facing);
        let holding = !seen.is_empty();
        if holding {
            self.note_first_phrase_sighting(walker, &seen, "на старте ходьбы");
        }
        self.movement.first_phrase = Some(FirstPhraseRun {
            walker,
            sighted: seen.into_iter().collect(),
            turning: Vec::new(),
            holding,
            checked_hexes: 0,
        });
        holding
    }

    fn note_first_phrase_sighting(&self, walker: usize, seen: &[usize], when: &str) {
        let names = seen
            .iter()
            .map(|&body| {
                format!(
                    "#{body} {}",
                    self.try_body(body).map_or("?", |p| p.sys_name.as_str())
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        eprintln!(
            "kdrport level {}: первая фраза: ходок #{walker} видит [{names}] {when} -- ходьба встаёт \
             (FirstPhraseDrv, sub_4E84F0)",
            self.level.name
        );
    }

    /// Слот 2 драйвера на каждом вошедшем гексе: новые замеченные в очередь; очередь непуста —
    /// ходьба встаёт на этом гексе. `true` — ходьба закрыта.
    pub(in crate::level::scene) fn first_phrase_gate(&mut self, walker: usize) -> bool {
        if !self
            .movement
            .first_phrase
            .as_ref()
            .is_some_and(|run| run.walker == walker && !run.holding)
        {
            return false;
        }
        let Some(active) = self.movement.active.iter().find(|a| a.index == walker) else {
            return false;
        };
        let live_hex = active
            .body
            .reached_hex()
            .unwrap_or_else(|| self.body(walker).hex);
        let position = active.body.position();
        let facing = active.body.facing();
        let run_accuracy = active.run_accuracy;
        let entered = active.body.hexes_traveled();
        if let Some(run) = self.movement.first_phrase.as_mut() {
            if run.checked_hexes == entered {
                return false;
            }
            run.checked_hexes = entered;
        }
        let seen = self.first_phrase_sightings(walker, live_hex, position, facing.to_degrees());
        if seen.is_empty() {
            return false;
        }
        self.note_first_phrase_sighting(walker, &seen, &format!("на гексе {live_hex}"));
        if let Some(run) = self.movement.first_phrase.as_mut() {
            run.sighted.extend(seen);
        }
        // Отказ слота 2 — штатный конец активности: штраф бега по вошедшим гексам, тот же хвост, что у
        // остановки замеченным врагом.
        if let Some(slot) = self.movement.active.iter().position(|a| a.index == walker) {
            self.movement.active.remove(slot);
        }
        if run_accuracy {
            self.apply_run_accuracy_fall(walker, entered);
        }
        self.halt_walk_at_hex(walker, live_hex, position, facing);
        true
    }

    /// Слот 1 с `a3 == 0` — ходьба кончилась (прибытие или любой обрыв): последний взгляд с места
    /// остановки (событие «стало видно» приходит и посреди гекса), и драйвер либо держит
    /// активность ради очереди, либо снимается.
    pub(in crate::level::scene) fn first_phrase_walk_ended(&mut self, walker: usize) {
        let Some(run) = self.movement.first_phrase.as_ref() else {
            return;
        };
        if run.walker != walker || run.holding {
            return;
        }
        if let Some(placement) = self.try_body(walker) {
            let (hex, position, facing) = (
                placement.hex,
                Vec3::from_array(placement.position),
                placement.facing_degrees,
            );
            let seen = self.first_phrase_sightings(walker, hex, position, facing);
            if !seen.is_empty() {
                self.note_first_phrase_sighting(walker, &seen, "в конце ходьбы");
            }
            if let Some(run) = self.movement.first_phrase.as_mut() {
                run.sighted.extend(seen);
            }
        }
        let Some(run) = self.movement.first_phrase.as_mut() else {
            return;
        };
        if run.sighted.is_empty() {
            self.movement.first_phrase = None;
        } else {
            run.holding = true;
        }
    }

    /// Держит ли первая фраза активность этого тела (ходок ждёт, пока NPC повернутся и скажут).
    #[must_use]
    pub(in crate::level::scene) fn first_phrase_holds(&self, body: Option<usize>) -> bool {
        self.movement
            .first_phrase
            .as_ref()
            .is_some_and(|run| run.holding && body.is_none_or(|body| run.walker == body))
    }

    /// Кадр держащего драйвера — `sub_4E85E0`: очередь замеченных → повороты лицом к ходоку; иначе
    /// повороты тикают по порядку, первый доигравший — разговор вида 2 (`sub_57EEE0`). Пока
    /// открыто окно реплики или играет сценарий, очередь стоит {ВЫВ}: у порта окно не модально.
    pub(in crate::level::scene) fn advance_first_phrase(&mut self, dt: f32) {
        let Some(run) = self.movement.first_phrase.as_ref() else {
            return;
        };
        if !run.holding {
            return;
        }
        let walker = run.walker;
        if self.is_gone(walker) {
            self.movement.first_phrase = None;
            return;
        }
        if !run.sighted.is_empty() {
            let sighted: Vec<usize> = run.sighted.iter().copied().collect();
            let mut turns = Vec::new();
            for body in sighted {
                if self.is_gone(body) {
                    continue;
                }
                let current = self.body(body).facing_degrees.to_radians();
                let target_facing = self.facing_from_body_to(body, walker).unwrap_or(current);
                turns.push(FirstPhraseTurn {
                    body,
                    target_facing,
                });
            }
            if let Some(run) = self.movement.first_phrase.as_mut() {
                run.sighted.clear();
                run.turning.extend(turns);
            }
            return;
        }
        if self.say.window.is_some() || self.script_leads_the_game() {
            return;
        }
        let turning = run.turning.clone();
        if turning.is_empty() {
            self.movement.first_phrase = None;
            return;
        }
        for (slot, turn) in turning.iter().enumerate() {
            if self.is_gone(turn.body) {
                if let Some(run) = self.movement.first_phrase.as_mut() {
                    run.turning.remove(slot);
                }
                return;
            }
            let current = self.body(turn.body).facing_degrees.to_radians();
            let (next, reached) = self.turn_step(turn.body, current, turn.target_facing, dt);
            self.set_body_facing(turn.body, next);
            if reached {
                if let Some(run) = self.movement.first_phrase.as_mut() {
                    run.turning.remove(slot);
                }
                self.first_phrase_talk(walker, turn.body);
                return;
            }
        }
    }

    /// `sub_57EEE0`: разговор вида 2 ходока с повернувшимся NPC, затем «сказана» (`slot5`).
    fn first_phrase_talk(&mut self, walker: usize, body: usize) {
        let Some(name) = self.try_body(body).map(|p| p.sys_name.clone()) else {
            return;
        };
        eprintln!(
            "kdrport level {}: первая фраза: #{body} {name:?} повернулся к #{walker} -- разговор \
             (sub_57EEE0)",
            self.level.name
        );
        self.note_trace(
            "first_phrase",
            Some(walker),
            Some(body),
            format!("name={name:?}"),
        );
        self.talk_to(body, &name);
        crate::logic::campaign::with(|campaign| campaign.first_phrase_mut().mark_said(&name));
    }
}
