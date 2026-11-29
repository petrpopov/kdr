//! Бой: силовой экран — постановка, жизнь по ходам игрока, перехват пули.

use crate::level::scene::*;

/// Что бросок несёт к цели: заряд щита, прочитанный у предмета в кадре броска (слот к приземлению уже пуст).
#[derive(Debug, Clone, PartialEq)]
pub(in crate::level::scene) struct ShieldCharge {
    /// Ходы жизни — колонка `charge` строки `equipment.txt` (`ThingInfo+100`, {ДИЗ 0x53EE60}: `charge` → `+0x64`).
    pub(in crate::level::scene) turns: i32,
    /// Радиус цилиндра — колонка `range` (`ThingInfo+112`, `sub_537F90`).
    pub(in crate::level::scene) radius: f32,
    /// Колонка `effects_visuals`: система эффекта щита (`spc_shield`, `spc_advanced_shield`).
    pub(in crate::level::scene) effect: String,
}

impl ShieldCharge {
    /// Заряд из строки `equipment.txt`; `None`, если у строки нет `charge` или `range` (прочерк в таблице).
    pub(in crate::level::scene) fn of(info: &crate::logic::items::EquipmentInfo) -> Option<Self> {
        Some(Self {
            turns: info.charge?,
            radius: info.range?,
            effect: info.effects_visuals.clone(),
        })
    }
}

/// Куда пуля упёрлась в щит: точка и имя эффекта (исход `5`).
#[derive(Debug, Clone, PartialEq)]
pub(in crate::level::scene) struct ShieldCatch {
    pub(in crate::level::scene) point: [f32; 3],
}

impl GameScene {
    /// `sub_5BEEE0` → `sub_52C8B0`: щит упал — запись в пул и живой эффект на точке (`sub_546DA0` = `sub_49EA10`, ключ — в записи).
    /// Зацикленный звук эффекта (`SndMov`, колонка `Sound File`) заводится вместе с ним и живёт, пока стоит запись ([`Self::tick_shields`]).
    pub(in crate::level::scene) fn place_shield(&mut self, at: [f32; 3], charge: &ShieldCharge) {
        let visual = self.start_pool_effect(&charge.effect, at);
        self.inflight
            .shields
            .place(crate::logic::shield::PlacedShield {
                position: at,
                turns_left: charge.turns,
                radius: charge.radius,
                effect: charge.effect.clone(),
                visual,
            });
        eprintln!(
            "kdrport level {}: SHIELD placed at {at:?}: r {:.1}, {} turn(s), effect {:?}",
            self.level.name, charge.radius, charge.turns, charge.effect
        );
    }

    /// `sub_5BEEE0` → `sub_52C680`: камера упала — запись в пул (`CameraSpectator`, `sub_524950`) и живой эффект на точке.
    pub(in crate::level::scene) fn place_camera(
        &mut self,
        at: [f32; 3],
        charge: &ShieldCharge,
        team: &str,
    ) {
        let visual = self.start_pool_effect(&charge.effect, at);
        self.inflight
            .cameras
            .place(crate::logic::shield::ThrownCamera {
                position: at,
                turns_left: charge.turns,
                range: charge.radius,
                effect: charge.effect.clone(),
                team: team.to_owned(),
                visual,
            });
        eprintln!(
            "kdrport level {}: CAMERA placed at {at:?}: range {:.1}, {} turn(s), effect {:?}, side {team:?}",
            self.level.name, charge.radius, charge.turns, charge.effect
        );
    }

    /// Эффект записи пула (`sub_546DA0`) и его зацикленный звук: слой эффекта строит `ActiveSound` сам и держит, пока жив {ПСК sub_4D2A50}.
    fn start_pool_effect(&mut self, effect: &str, at: [f32; 3]) -> effects::EffectHandle {
        let clock = self.world.clock_seconds;
        let visual = self
            .audio
            .effects
            .play_at(&self.audio.effect_table, effect, at, clock);
        if self.world_is_drawn() {
            if let Some((group, variant)) = self.audio.effect_table.system_sound(effect) {
                if group == crate::logic::sound::GROUP_LOOPING {
                    self.audio
                        .sound
                        .start_loop(visual.key(), group, &variant, at);
                } else {
                    self.audio.sound.emit_at(group, &variant, at);
                }
            }
        }
        visual
    }

    /// Остановить эффект ушедшей записи пула вместе с его звуком (`sub_546470`).
    fn stop_pool_effect(&mut self, visual: effects::EffectHandle) {
        self.audio.sound.stop_loop(visual.key());
        self.audio.effects.stop(visual);
    }

    /// Начало хода игрока — `HumanPlayer` слот 1 (`sub_557510`, событие `{своя сторона, 0}`) зовёт `sub_52C460` (камеры) и `sub_52C4C0` (щиты): счётчик каждой записи `-1`, нулевая уходит вместе с эффектом (`sub_546470`).
    pub(in crate::level::scene) fn tick_shields(&mut self) {
        let gone_cameras = self.inflight.cameras.tick_turn();
        let gone_shields = self.inflight.shields.tick_turn();
        for visual in gone_cameras.into_iter().chain(gone_shields) {
            self.stop_pool_effect(visual);
        }
    }

    /// Сейв: пулы щитов и камер (`logic_shield_pool`, `logic_camera_pool`), по порядку гнёзд.
    pub(in crate::level::scene) fn saved_shield_pools(
        &self,
    ) -> (
        Vec<crate::logic::saves::SaveShield>,
        Vec<crate::logic::saves::SaveThrownCamera>,
    ) {
        let shields = self
            .inflight
            .shields
            .iter()
            .map(|shield| crate::logic::saves::SaveShield {
                position: shield.position,
                turns_left: shield.turns_left,
                radius: shield.radius,
                effect: shield.effect.clone(),
            })
            .collect();
        let cameras = self
            .inflight
            .cameras
            .iter()
            .map(|camera| crate::logic::saves::SaveThrownCamera {
                position: camera.position,
                turns_left: camera.turns_left,
                range: camera.range,
                effect: camera.effect.clone(),
                team: camera.team.clone(),
            })
            .collect();
        (shields, cameras)
    }

    /// Загрузка пулов (`sub_52E0C0`/`sub_52D280`, чтение): прежние записи уходят с эффектами, записанные ставятся заново; эффект и звук заводятся от имени и точки (`sub_546DA0`).
    pub(in crate::level::scene) fn restore_shield_pools(
        &mut self,
        shields: Option<&[crate::logic::saves::SaveShield]>,
        cameras: Option<&[crate::logic::saves::SaveThrownCamera]>,
    ) {
        if let Some(saved) = shields {
            for visual in self.inflight.shields.clear() {
                self.stop_pool_effect(visual);
            }
            for shield in saved {
                self.place_shield(
                    shield.position,
                    &ShieldCharge {
                        turns: shield.turns_left,
                        radius: shield.radius,
                        effect: shield.effect.clone(),
                    },
                );
            }
        }
        if let Some(saved) = cameras {
            for visual in self.inflight.cameras.clear() {
                self.stop_pool_effect(visual);
            }
            for camera in saved {
                self.place_camera(
                    camera.position,
                    &ShieldCharge {
                        turns: camera.turns_left,
                        radius: camera.range,
                        effect: camera.effect.clone(),
                    },
                    &camera.team,
                );
            }
        }
    }

    /// Какие тела другой стороны видят брошенные камеры команды `team`: в радиусе камеры по горизонтали и на открытой линии от камеры до точки тела ({ПСК sub_527D20}: `range² > dx² + dy²`, затем `sub_521180` от позиции камеры).
    /// Точки тела — те же две выборки, что у зрения бойцов ([`vision::sample_points`]).
    #[must_use]
    pub(in crate::level::scene) fn camera_seen_bodies(&self, team: &str) -> Vec<usize> {
        let cameras: Vec<_> = self
            .inflight
            .cameras
            .iter()
            .filter(|camera| camera.team == team)
            .collect();
        if cameras.is_empty() {
            return Vec::new();
        }
        self.bodies()
            .filter(|&(index, placement)| {
                placement.team != team
                    && !self.is_gone(index)
                    && cameras.iter().any(|camera| {
                        let position = self
                            .live_pose(index)
                            .map_or(placement.position, |pose| pose.position);
                        vision::sample_points(position, placement.stance.is_crouching())
                            .into_iter()
                            .any(|point| {
                                camera.reaches(point)
                                    && !self.vision_occluded(camera.position, point)
                            })
                    })
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// Хвост `sub_5208F0`: упирается ли пуля `дуло → точка` в какой-либо щит. Луч не ограничен по длине и перекрывает всё остальное, что трасса нашла (побеждает последний щит пула).
    /// `None` и когда щитов нет, и когда дуло совпало с точкой.
    #[must_use]
    pub(in crate::level::scene) fn shield_catching(
        &self,
        muzzle: [f32; 3],
        aim: [f32; 3],
    ) -> Option<ShieldCatch> {
        if self.inflight.shields.is_empty() {
            return None;
        }
        let direction = [aim[0] - muzzle[0], aim[1] - muzzle[1], aim[2] - muzzle[2]];
        if direction.iter().all(|c| c.abs() <= f32::EPSILON) {
            return None;
        }
        self.inflight
            .shields
            .ray_hit(muzzle, direction)
            .map(|(hit, _)| ShieldCatch { point: hit.point })
    }

    /// Пуля перехвачена щитом: трассер идёт до точки на стенке, патрон потрачен; эффект `hit_shield` и блок урона пули `blast` срабатывают при ПРИЛЁТЕ ([`Self::shield_hit_arrived`]).
    /// Возврат — момент прилёта (как у любого трассера).
    pub(in crate::level::scene) fn shield_stops_bullet(
        &mut self,
        trace_effect: &str,
        muzzle: [f32; 3],
        catch: &ShieldCatch,
        blast: Option<explosion::Blast>,
    ) -> f32 {
        let arrive_at = self.play_tracer_effect(trace_effect, muzzle, catch.point);
        self.inflight.shield_arrivals.push((catch.point, blast));
        arrive_at
    }

    /// Прилёт без цели: если это точка перехвата щитом — `sub_5B9D60` исход `5` → `hit_shield` в точке, затем блок урона пули в той же точке. `true`, когда прилёт был щитовым и дальше ничего не делается.
    /// {ДИЗ} Щит урон не гасит, он только останавливает луч: `sub_5BA080` для исхода `5` зовёт слот 3 `DamagerImp` (`sub_523810`) → слот 3 `ParadiseExpMan`, а в его vtable (`0x682C44`) слоты 1, 2 и 3 — одна `sub_40D5A0`, та же, что у попадания. Блок радиуса `damage_radius` ложится на стенку цилиндра:
    /// обычная пуля (`0.1`) достаёт лишь тело, чей ящик в 10 см от точки, и не стрелка; снаряд (ракета, граната подствольника, взрывной патрон, `high_energy`) взрывается на стенке и бьёт всех внутри в своём радиусе, стрелка тоже.
    pub(in crate::level::scene) fn shield_hit_arrived(
        &mut self,
        shooter: usize,
        point: [f32; 3],
    ) -> bool {
        let Some(index) = self
            .inflight
            .shield_arrivals
            .iter()
            .position(|(caught, _)| *caught == point)
        else {
            return false;
        };
        let (_, blast) = self.inflight.shield_arrivals.swap_remove(index);
        let system = effects::ShotEffects::name_for(effects::OUTCOME_HIT_SHIELD, "").to_owned();
        let system = system.as_str();
        let hidden = self.inflight.brawl_presentation_hidden
            && !blast.is_some_and(|blast| self.brawl_blast_reaches_squad(point, blast.radius));
        self.with_brawl_presentation(hidden, |scene| {
            if !system.is_empty() {
                // Звук слоя играет [`Self::play_explosion_effect`]. `sub_5BA080` зовёт слот 4 игрока эффектов (`sub_5BA5E0`) → `sub_546EA0`: «посадка на землю» (Ground), единственный маршрут, что порождает `ShieldEffect` (40) и `FlashEffect` (29/32) строки `hit_shield`.
                scene.play_explosion_effect(system, point);
            }
            if let Some(template) = blast {
                let blast = explosion::Blast { point, ..template };
                let spare = blast.spares_shooter().then_some(shooter);
                // Эффект исхода `5` уже сыгран выше: `ParadiseExpMan` своих эффектов не играет.
                scene.detonate_blast(shooter, &blast, "", "shield", spare);
            }
        });
        true
    }

    /// Брошенные камеры: точка, ходы, радиус, команда — шов тестов.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_cameras(&self) -> Vec<([f32; 3], i32, f32, String)> {
        self.inflight
            .cameras
            .iter()
            .map(|camera| {
                (
                    camera.position,
                    camera.turns_left,
                    camera.range,
                    camera.team.clone(),
                )
            })
            .collect()
    }

    /// Номера и точки поставленных щитов — шов тестов и диагностики.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_shields(&self) -> Vec<([f32; 3], i32, f32)> {
        self.inflight
            .shields
            .iter()
            .map(|shield| (shield.position, shield.turns_left, shield.radius))
            .collect()
    }

    /// Шов полигона: какие тела видят брошенные камеры команды `team` ([`Self::camera_seen_bodies`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_camera_seen_bodies(&self, team: &str) -> Vec<usize> {
        self.camera_seen_bodies(team)
    }

    /// Шов полигона: снять все брошенные камеры вместе с эффектами (как истечение срока).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_clear_cameras(&mut self) {
        for visual in self.inflight.cameras.clear() {
            self.stop_pool_effect(visual);
        }
    }

    /// Шов полигона: снять все щиты вместе с эффектами (как истечение срока).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_clear_shields(&mut self) {
        for visual in self.inflight.shields.clear() {
            self.stop_pool_effect(visual);
        }
    }
}
