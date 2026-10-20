//! Дульные точки выстрела: кость ствола, дула техники, вспышка.

use super::*;

impl GameScene {
    /// Мировая матрица кости ЖИВОЙ позы тела `body` (`objWorld ∘ boneMatrix`); `None` — тела нет в популяции рендера или оно ещё не позировано (безоконный прогон, первый кадр).
    pub(in crate::level::scene) fn shot_bone_world(
        &self,
        body: usize,
        bone: &str,
    ) -> Option<glam::Mat4> {
        let drawn = self.drawn_body(body)?;
        self.world.gpu.as_ref()?.character_bone_world(drawn, bone)
    }

    /// Точка вылета пули — дуло, а не голова. `sub_5BA800` на КАЖДОЙ пуле зовёт слот 5 стрелка с `barrel` оружия и кладёт ответ в `mgr+12` — точку, из которой идут проверка линии, трасса пули и трассер ({ДИЗ 0x5BA843..0x5BA852}: `lea esi,[edi+0xC]; push esi; lea eax,[edi+0x38]; push eax; call 0x5466E0`;
    /// `mgr+0x38` — столбец `barrel` оружия, `ShootManagerDetails::Initializer` `sub_5BA9C0` кладёт его через `sub_537840`). Слот 5 человека — `sub_444CB0`: кость `Bip01 R Hand`, точка через матрицу кости, затем мировую ([`shot::muzzle_world`]); слот 5 машины — `sub_444DC0`: кость под флагом `Vehicle+0x3E0` из пары `Bone one`/`Bone two` строки `vehicle.txt`, точка ноль, то есть начало кости ([`crate::logic::vehicle_muzzle`]).
    /// Здесь — ПОДСМОТР без переключения флага (подсказка, отладка); настоящий вызов пули — [`Self::fire_bullet_muzzle`].
    /// ЗАПАСНОЙ путь — высота глаз ([`vision::eye_height`]), где раньше стартовали все пули: безоконный прогон и тело, ещё не позированное, кости не имеют {ВЫВ}. У оригинала при отсутствии кости ответ — нулевой вектор (`sub_444CB0` обнуляет выход), порт берёт глаз, а не начало мира.
    pub(in crate::level::scene) fn bullet_muzzle(
        &self,
        shooter: usize,
        barrel: Option<[f32; 3]>,
    ) -> Vec3 {
        let Some(body) = self.try_body(shooter) else {
            return Vec3::ZERO;
        };
        let vehicle_bone = body.is_vehicle.then(|| {
            let cycle = self.muzzle_cycle(shooter);
            self.vehicle_muzzles(shooter)
                .map(|row| row.bones[usize::from(cycle.0)].clone())
                .unwrap_or_else(|| body.muzzle_bone.clone())
        });
        let (bone, local) = match &vehicle_bone {
            Some(bone) => (bone.as_str(), Vec3::ZERO),
            None => (
                crate::model::attachment::HELD_ITEM_BONE,
                barrel.map_or(Vec3::ZERO, Vec3::from_array),
            ),
        };
        if !bone.is_empty() {
            if let Some(attachment) = self.shot_bone_world(shooter, bone) {
                // Матрица кости уже содержит мировую матрицу тела: две матрицы оригинала (кость, затем тело) сложены в одну.
                return shot::muzzle_world(glam::Mat4::IDENTITY, attachment, local);
            }
        }
        Vec3::new(
            body.position[0],
            body.position[1],
            vision::eye_height(body.position[2], body.stance == movepoints::Stance::Crouch),
        )
    }

    /// Вызов слота 5 пулей (`sub_5BA800`): точка [`Self::bullet_muzzle`], затем у машины флаг `Vehicle+0x3E0` переключается, если кость нашлась ({ДИЗ 0x444E2E} `xor [esi+3E0h], 1`).
    pub(in crate::level::scene) fn fire_bullet_muzzle(
        &self,
        shooter: usize,
        barrel: Option<[f32; 3]>,
    ) -> Vec3 {
        let point = self.bullet_muzzle(shooter, barrel);
        self.call_vehicle_muzzle(shooter, false);
        point
    }

    /// Две кости дула и вызов гильзы машины `shooter` по её `sys_name` ([`LevelData::vehicle_muzzles`]); `None` — не машина или строки нет.
    pub(in crate::level::scene) fn vehicle_muzzles(
        &self,
        shooter: usize,
    ) -> Option<&crate::logic::vehicle_muzzle::VehicleMuzzles> {
        let body = self.try_body(shooter)?;
        if !body.is_vehicle {
            return None;
        }
        let rows = self.level.vehicle_muzzles.get_or_init(|| {
            crate::logic::people::PeopleTables::load(&self.level.assets)
                .map(|people| {
                    people
                        .tech
                        .values()
                        .filter_map(|tech| {
                            people.vehicle_of(tech).map(|vehicle| {
                                (
                                    tech.sys_name.clone(),
                                    crate::logic::vehicle_muzzle::VehicleMuzzles::new(
                                        &vehicle.bone_one,
                                        &vehicle.bone_two,
                                        &tech.shells_effect,
                                    ),
                                )
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        });
        rows.get(&body.sys_name)
    }

    /// Флаг `Vehicle+0x3E0` машины `shooter` ([`CombatInFlight::muzzle_cycles`]); нет записи — первая кость.
    pub(in crate::level::scene) fn muzzle_cycle(
        &self,
        shooter: usize,
    ) -> crate::logic::vehicle_muzzle::MuzzleCycle {
        self.inflight
            .muzzle_cycles
            .borrow()
            .get(&shooter)
            .copied()
            .unwrap_or_default()
    }

    /// Нашлась ли кость `bone` в скелете машины (`sub_4557A0 >= 0`). Без позы (безоконный прогон, тело ещё не нарисовано) скелет не спросить — кость поставки считается найденной {ВЫВ}.
    pub(super) fn muzzle_bone_found(&self, shooter: usize, bone: &str) -> bool {
        let posed = self.world.gpu.is_some() && self.drawn_body(shooter).is_some();
        !posed || self.shot_bone_world(shooter, bone).is_some()
    }

    /// Вызов(ы) слота 5 машины с переключением флага: `effects == false` — пуля (`sub_5BA800`), `true` — слот 2 игрока эффектов (`sub_5BA440`: вспышка, затем гильза `sub_5BA3B0`). Ответ — кость пули или вспышки; `None` — не машина или кости нет.
    pub(super) fn call_vehicle_muzzle(&self, shooter: usize, effects: bool) -> Option<String> {
        let row = self.vehicle_muzzles(shooter)?;
        let mut cycle = self.muzzle_cycle(shooter);
        let found = |bone: &str| self.muzzle_bone_found(shooter, bone);
        let bone = if effects {
            row.effect_calls(&mut cycle, found)
        } else {
            row.call(&mut cycle, found)
        }
        .map(str::to_owned);
        self.inflight
            .muzzle_cycles
            .borrow_mut()
            .insert(shooter, cycle);
        bone
    }

    /// Точка вспышки выстрела — отдельный вызов слота 5 стрелка. `sub_5BA440` (слот 2 игрока эффектов) сам спрашивает у стрелка дуло {ДИЗ 0x5BA55C}, а не берёт точку пули. У человека слот 5 — `sub_444CB0` (кость `Bip01 R Hand`, без состояния): точка вспышки = точка пули.
    /// У машины слот 5 — `sub_444DC0` с флагом костей ([`crate::logic::vehicle_muzzle`]): после пули флаг указывает на другую кость, и вспышка встаёт на неё; вызов гильзы (`sub_5BA3B0`, у паука) переключает флаг ещё раз — стволы паука чередуются по пулям, у ракетного танка все ракеты из `Bone one`.
    /// Зовётся на КАЖДОЙ пуле под поднятым миром, есть у машины вспышка или нет: флаг переключает сам вызов, не эффект.
    /// ЗАПАСНОЙ путь — точка пули (`muzzle`): нет кости, нет позы или кость не нашлась (`sub_4557A0 < 0` у оригинала тоже ничего не переключает).
    pub(in crate::level::scene) fn flash_muzzle(&self, shooter: usize, muzzle: Vec3) -> Vec3 {
        let Some(bone) = self.call_vehicle_muzzle(shooter, true) else {
            return muzzle;
        };
        self.shot_bone_world(shooter, &bone)
            .map_or(muzzle, |attachment| {
                shot::muzzle_world(glam::Mat4::IDENTITY, attachment, Vec3::ZERO)
            })
    }
}
