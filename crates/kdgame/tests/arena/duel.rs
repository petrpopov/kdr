//! Дуэль: одна площадка, стрелок, цель, серия выстрелов настоящими путями игры.
//!
//! Площадка — самая длинная ровная полоса гексов уровня ([`crate::lane`]), с карты сняты все тела. Стрелок и цель садятся синтетической строкой спавна ([`GameScene::debug_spawn_row`] — та же скриптовая расстановка, что у `spawnz`). Выстрел идёт дверью игры: враг — дверью ИИ (`AiWorld::fire` → `fire_between`), свой и взломанный — кликом игрока (выделение + курсор на цели + ЛКМ, `handle_tactical_click`).

use std::rc::Rc;

use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::alignment::Relation;
use kdgame::logic::spawn::Section;

use crate::lane::Lane;
use crate::roster::{self, Shooter, State, TargetKind};

/// Через какую дверь отдан приказ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Door {
    /// Решение ИИ: `AiWorld::fire` (бросок режима огня + `fire_between`).
    Ai,
    /// Клик игрока: выделить стрелка, курсор на цель, ЛКМ.
    Click,
}

/// Один выстрел: всё, что снято со сцены.
#[derive(Debug, Clone, Default)]
pub struct ShotRecord {
    /// Активность выстрела началась (`shot_start`).
    pub started: bool,
    /// Отказ с причиной: фабрика (`shot_rejected`), линия огня (`shot_no_line`), пуля не вылетела (`bullet_not_fired`), клик не дал выстрела.
    pub refusal: Option<String>,
    pub mp_spent: i32,
    pub rounds_spent: Option<i32>,
    /// По пуле: попала ли (`landed`), точность в процентах.
    pub bullets: Vec<(bool, u32)>,
    /// Урон по слотам попаданий (`shot_damage`), как напечатан.
    pub damage: Vec<String>,
    pub hp_before: i32,
    pub hp_after: i32,
    pub died: bool,
    /// Очки хода цели до/после — шок снимает их, а не ОЗ.
    pub target_mp_lost: i32,
    /// Сколько точности потеряла цель (электричество снимает её, а не ОЗ) — из события `stun`.
    pub target_accuracy_lost: f32,
    /// Время от начала выстрела до первого прилёта (секунды часов уровня).
    pub flight: Option<f32>,
    pub effects: Vec<String>,
    pub sounds: Vec<String>,
    /// Клипы, заказанные выстрелом стрелку.
    pub shooter_clips: Vec<String>,
    /// Новые строки ленты событий.
    pub messages: Vec<String>,
    pub smashed: Vec<String>,
    /// Стрелок погиб в этом выстреле (взрыв цели при гибели задел его).
    pub shooter_died: bool,
}

/// Площадка с загруженным уровнем.
pub struct Arena {
    pub scene: GameScene,
    pub lane: Lane,
    record: usize,
}

impl Arena {
    /// Загрузить уровень с закреплённым зерном, снять с него всех, закрепить боевой режим (ИИ не думает: кадров сцены полигон не гонит).
    pub fn new(assets: &Rc<Assets>, level: &str, seed: u32) -> Self {
        kdgame::logic::rng::pin_seed(Some(seed));
        let mut scene = GameScene::load(Rc::clone(assets), level)
            .unwrap_or_else(|error| panic!("{level} не загрузился: {error}"));
        kdgame::logic::rng::pin_seed(None);
        let everyone: Vec<usize> = scene.body_numbers().collect();
        for number in everyone {
            scene.debug_disappear_body(number);
        }
        scene.debug_pin_combat_mode(Some(true));
        let lane = scene
            .debug_grid()
            .and_then(crate::lane::longest_lane)
            .unwrap_or_else(|| panic!("{level}: на сетке нет ровной полосы"));
        Arena {
            scene,
            lane,
            record: 9000,
        }
    }

    /// Посадить тело по строке на гекс; полные очки хода.
    pub fn spawn(
        &mut self,
        mut entry: kdgame::logic::spawn::SpawnEntry,
        hex: usize,
    ) -> Option<usize> {
        self.record += 1;
        entry.record = self.record;
        let vehicle_team = (entry.section == Section::Vehicles).then(|| entry.team.clone());
        let number = self.scene.debug_spawn_row(entry, hex);
        if number == 0 {
            return None;
        }
        // Скриптовый проход (`spawnz`) сажает технику «ничьей» — слот спавнера без чтения колонки `team` (`spawn_runtime::populate_with_rules`), а техника карты, загруженной по таблице, получает сторону из колонки (`sub_549160`, {ДИЗ 0x54ECE0..0x54ECF3}). Полигон изображает табличную технику: слово стороны пишется по строке.
        if vehicle_team.as_deref() == Some("enemy") {
            self.scene
                .debug_set_body_team(number, kdgame::logic::registry::TEAM_ENEMY);
        }
        self.scene.debug_set_current_mp(number, 999);
        Some(number)
    }

    /// Стрелок в нужном состоянии на гексе `lane[1]`; для «взломан» рядом (`lane[0]`) садится Хакер и взламывает его кликом режима взлома. `Err` — причина, по которой стрелка нет.
    pub fn place_shooter(&mut self, shooter: &Shooter, state: State) -> Result<usize, String> {
        let hex = self.lane.hexes[1];
        let team = "enemy";
        // Метка ИИ `pt_p` — патрульная техника полиции (`ai.txt`), как у дронов на `police_dept`: фракция стрелка-врага.
        let mut entry = roster::row(Section::Vehicles, &shooter.sys_name, team, 0);
        entry.label = "pt_p".to_owned();
        let number = self
            .spawn(entry, hex)
            .ok_or_else(|| format!("{} не посажен", shooter.sys_name))?;
        if state != State::Hacked {
            return Ok(number);
        }
        let hacker = self
            .spawn(
                roster::row(Section::People, "player", "player", 0),
                self.lane.hexes[0],
            )
            .ok_or("Хакер не посажен")?;
        // Мудрость Хакера поднята до предела: полигон проверяет выстрел ВЗЛОМАННОГО, а не шанс взлома (гейт `sub_562040` «мудрости мало» иначе не пускает к сильным роботам). Сам взлом — тот же путь, что клик в режиме взлома.
        self.scene.debug_set_wisdom(hacker, 1000);
        for _attempt in 0..20 {
            self.scene.debug_set_current_mp(hacker, 999);
            if !self.scene.debug_select(hacker) {
                return Err("Хакера не выделить".to_owned());
            }
            if self.scene.debug_hack(number) {
                break;
            }
        }
        let joined = self.scene.body(number).team == "player";
        // Хакер остаётся рядом, как в игре (взлом — только вплотную): он стоит ПОЗАДИ робота (`lane[0]`), вне линии огня вдоль полосы.
        if joined {
            self.scene.debug_set_current_mp(number, 999);
            Ok(number)
        } else {
            Err("взлом не удался за 20 попыток".to_owned())
        }
    }

    /// Цель вида `kind` на стороне, враждебной стрелку, на расстоянии около `distance`. Возвращает номер и фактическое расстояние.
    pub fn place_target(
        &mut self,
        kind: TargetKind,
        shooter_team: &str,
        distance: f32,
    ) -> Option<(usize, f32)> {
        let team = if shooter_team == "player" {
            "enemy"
        } else {
            "player"
        };
        // Полоса начинается с `lane[0]` (место Хакера), стрелок на `lane[1]`: шаги считаются от стрелка.
        let (hex, actual) = self.lane.hex_from_shooter(distance);
        let number = self.spawn(roster::target_row(kind, team, 0), hex)?;
        Some((number, actual))
    }

    /// Враждебность полиции и игрока в обе стороны — цели полигона полицейские.
    pub fn make_police_hostile(&mut self) {
        self.scene
            .debug_set_relation("police", "player", Relation::Enemy);
        self.scene
            .debug_set_relation("player", "police", Relation::Enemy);
    }

    /// Один выстрел стрелка по цели через дверь `door`.
    pub fn shoot(&mut self, shooter: usize, target: usize, door: Door) -> ShotRecord {
        let scene = &mut self.scene;
        scene.debug_set_current_mp(shooter, 999);
        // Полигон мерит один выстрел, а не запас патронов машины (`tech.txt` `shots`): без пополнения конечный остаток кончался бы посреди матрицы.
        scene.debug_set_tech_ammo(shooter, 1_000_000);
        let _ = scene.debug_drain_trace();
        scene.debug_clear_effects();
        scene.debug_clear_messages();
        let sounds_before = scene.debug_emit_requests();
        let messages_before = scene.debug_messages().len();
        let mp_before = scene
            .try_body(shooter)
            .and_then(|body| body.current_mp)
            .unwrap_or(0);
        let rounds_before = scene.debug_rounds(shooter);
        let hp_before = scene.body(target).health.map_or(0, |h| h.current);
        let target_mp_before = scene.body(target).current_mp.unwrap_or(0);
        let mut record = ShotRecord {
            hp_before,
            ..ShotRecord::default()
        };
        let mut click_note = None;
        let accepted = match door {
            Door::Ai => scene.debug_fire_between(shooter, target),
            Door::Click => {
                if !scene.debug_select(shooter) {
                    click_note = Some("стрелка нельзя выделить".to_owned());
                }
                let manager = scene.debug_click_body(target);
                let playing = scene.debug_shot_playing();
                if !playing && click_note.is_none() {
                    click_note = Some(format!(
                        "клик (менеджер курсора {manager}, враждебна ли цель стрелку: {}, сторона цели {:?}) не дал выстрела",
                        scene.debug_hostile_between(shooter, target),
                        scene.body(target).team,
                    ));
                }
                playing
            }
        };
        if accepted {
            record.shooter_clips = scene
                .debug_finish_shot()
                .into_iter()
                .filter(|(index, _)| *index == shooter)
                .map(|(_, action)| format!("{action:?}"))
                .collect();
        }
        record.effects = scene
            .debug_effect_systems()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let fresh = scene.debug_emit_requests().wrapping_sub(sounds_before) as usize;
        let sounds = scene.debug_emit_log();
        record.sounds = sounds[sounds.len().saturating_sub(fresh)..].to_vec();
        let messages = scene.debug_messages();
        record.messages = messages[messages_before.min(messages.len())..].to_vec();
        let mut started_at = None;
        for event in scene.debug_drain_trace() {
            match event.kind.as_str() {
                "shot_start" => {
                    record.started = true;
                    started_at = Some(event.seconds);
                }
                "shot_rejected" | "bullet_not_fired" => {
                    record
                        .refusal
                        .get_or_insert(format!("{}: {}", event.kind, event.data));
                }
                "shot_no_line" => {
                    record.refusal.get_or_insert("нет линии огня".to_owned());
                }
                "shot_hit" => {
                    let landed = event.data.contains("landed=true");
                    let accuracy = event
                        .data
                        .strip_prefix("acc=")
                        .and_then(|rest| rest.split('%').next())
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(0);
                    record.bullets.push((landed, accuracy));
                    if record.flight.is_none() {
                        record.flight = started_at.map(|start| event.seconds - start);
                    }
                }
                "shot_damage" => record.damage.push(event.data),
                "stun" => {
                    // `... accuracy 70 -> 52`
                    if let Some(rest) = event.data.split("accuracy ").nth(1) {
                        let mut parts = rest.split(" -> ");
                        let before: f32 = parts
                            .next()
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(0.0);
                        let after: f32 = parts
                            .next()
                            .and_then(|v| v.trim().parse().ok())
                            .unwrap_or(before);
                        record.target_accuracy_lost += (before - after).max(0.0);
                    }
                }
                "object_smash" => record.smashed.push(event.data),
                _ => {}
            }
        }
        if !accepted && record.refusal.is_none() {
            record.refusal = Some(click_note.unwrap_or_else(|| {
                "приказ не дал выстрела, причина в трассе не названа".to_owned()
            }));
        }
        let after = scene.try_body(target);
        record.hp_after = after.and_then(|body| body.health).map_or(0, |h| h.current);
        record.died = after.is_none_or(|body| body.is_gone());
        record.target_mp_lost = target_mp_before
            - after
                .and_then(|body| body.current_mp)
                .unwrap_or(target_mp_before);
        record.mp_spent = mp_before
            - scene
                .try_body(shooter)
                .and_then(|body| body.current_mp)
                .unwrap_or(mp_before);
        record.shooter_died = scene.try_body(shooter).is_none_or(|body| body.is_gone());
        record.rounds_spent = match (rounds_before, scene.debug_rounds(shooter)) {
            (Some(before), Some(after)) => Some(before - after),
            _ => None,
        };
        record
    }

    /// Вернуть цели здоровье и очки хода между выстрелами серии (убитую — снять, её пересадит вызывающий).
    pub fn heal(&mut self, target: usize) {
        if let Some(health) = self.scene.try_body(target).and_then(|body| body.health) {
            self.scene.debug_set_body_health(target, health.max);
        }
        self.scene.debug_set_current_mp(target, 999);
    }

    pub fn remove(&mut self, number: usize) {
        if self.scene.try_body(number).is_some() {
            self.scene.debug_disappear_body(number);
        }
    }
}
