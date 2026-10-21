//! Действия консоли над телами, идущие через настоящие пути движка: лечение, убийство, характеристики, вещи, отношения фракций.

use crate::level::scene::*;
use crate::logic::pol::world::ScriptWorld;

/// Исход `set_stat`: было и стало (действующее значение, как на листе персонажа).
pub(in crate::level::scene) struct TraitChange {
    pub(in crate::level::scene) before: i32,
    pub(in crate::level::scene) after: i32,
}

impl GameScene {
    /// Тело живо для команды консоли: есть в реестре, не выбыло и не труп.
    pub(in crate::level::scene) fn cheat_alive(&self, number: usize) -> Result<(), String> {
        let placement = self
            .try_body(number)
            .ok_or_else(|| Self::no_such_body(number))?;
        if placement.is_gone() || placement.corpse.is_some() {
            return Err(format!("{} уже мёртв", self.body_id(number)));
        }
        Ok(())
    }

    /// Положить вещь в рюкзак тела `target` — тот же писатель, что у скриптового `give` и подбора с земли (`sub_516F50`, [`Inventory::insert`](crate::logic::death::Inventory::insert)), и тот же пересчёт веса, что при открытии листа ([`Self::refresh_movement_of`]). Возвращает слот.
    pub(in crate::level::scene) fn cheat_hand_over(
        &mut self,
        target: usize,
        thing: crate::logic::carried::Carried,
    ) -> Result<usize, String> {
        self.cheat_alive(target)?;
        let slot = self
            .try_body_mut(target)
            .ok_or_else(|| Self::no_such_body(target))?
            .inventory
            .insert(crate::logic::death::Group::Backpack, thing)
            .map_err(|_| "рюкзак отказал".to_owned())?;
        self.refresh_movement_of(target);
        Ok(slot)
    }

    /// Лечение на `amount` очков (без числа — до максимума) тем же писателем здоровья, что аптечка и пуля: `Health::apply_delta` (`sub_5142C0`), следом штрафы характеристик (`sub_526B50`) и каналы ран (`sub_526BE0`). Возвращает (было, стало).
    pub(in crate::level::scene) fn cheat_heal(
        &mut self,
        number: usize,
        amount: Option<i32>,
    ) -> Result<(i32, i32), String> {
        self.cheat_alive(number)?;
        let before = self
            .try_body(number)
            .and_then(|body| body.health)
            .ok_or_else(|| format!("у {} здоровье не ведётся", self.body_id(number)))?;
        let mut after = before;
        after.apply_delta(amount.unwrap_or(before.max - before.current).max(0));
        self.cheat_write_health(number, before, after);
        Ok((before.current, after.current))
    }

    /// Запись нового здоровья со всеми хвостами писателя (общий вывод для лечения и убийства).
    fn cheat_write_health(
        &mut self,
        number: usize,
        before: crate::logic::health::Health,
        after: crate::logic::health::Health,
    ) {
        let delta = after.current - before.current;
        let Some(body) = self.try_body_mut(number) else {
            return;
        };
        body.stat_penalties.after_health_change(delta, after);
        body.health = Some(after);
        self.wound_channels_after_health_change(number, delta, after);
    }

    /// Консольное `unstick` {ОТСТ порта}: снять то, что держит ввод игрока ([`Self::activity_in_flight`]) без хозяина — объекты слежения камеры, поворот, держащую первую фразу и ходьбы (место ходока финализируется хвостом смерти посреди ходьбы, [`Self::stop_walk_on_death`]). Выстрел и летящая граната не трогаются: у них свой конец, их только называет снимок. Возвращает снимок до и что снято.
    pub(in crate::level::scene) fn cheat_unstick(&mut self) -> Vec<String> {
        let mut lines = vec![format!("до: {}", self.stall_snapshot())];
        let takes = self.rig.takes.len() + self.rig.damage_takes.len();
        self.rig.takes.clear();
        self.rig.damage_takes.clear();
        self.ui.forms.set_camera_take(false);
        let rotation = self.turn.active_rotation.take().is_some();
        let phrase = self.first_phrase_holds(None);
        if let Some(run) = self.movement.first_phrase.as_mut() {
            run.holding = false;
        }
        let walkers: Vec<usize> = self
            .movement
            .active
            .iter()
            .map(|active| active.index)
            .collect();
        for &walker in &walkers {
            self.stop_walk_on_death(walker);
        }
        self.overlay.invalidate();
        lines.push(format!(
            "снято: объектов слежения камеры {takes}, поворот {rotation}, первая фраза {phrase}, ходьб {} {walkers:?}",
            walkers.len()
        ));
        lines.push(format!(
            "ввод заперт активностью: {}",
            self.activity_in_flight()
        ));
        lines
    }

    /// Начислить опыт тем же путём, что раздача за убийство и скрипт `exp(N)` (`Experience::give` ≙ `sub_514190`, пороги сцены, `levelup_rise` тела): подъём уровня платит очки развития и играет звук подъёма.
    pub(in crate::level::scene) fn cheat_give_experience(&mut self, number: usize, delta: i32) {
        let thresholds = self.level.level_thresholds.clone();
        let Some(placement) = self.try_body_mut(number) else {
            return;
        };
        let rise = placement.levelup_rise;
        let Some(pool) = placement.experience.as_mut() else {
            return;
        };
        let raised = pool.give(&thresholds, delta, rise);
        self.play_levelup_if_raised(number, raised);
    }

    /// Убить тело ТЕМ ЖЕ путём, что смерть от выстрела: пул ОЗ обнуляется писателем здоровья ([`Self::apply_bullet_damage`]), затем [`Self::retire_dead_body`] — оповещения `3`/`6` (триггеры `on_dead`/`dead(X)`, наблюдатель цели `eliminate`, счётчики убитых), опыт, мораль, лут, стратегия гибели. Убийца — первый живой боец отряда (опыт и «игрок убил рядового фракции» засчитываются, как от его выстрела), кроме случая, когда убивают самого отрядного.
    pub(in crate::level::scene) fn cheat_kill(&mut self, number: usize) -> Result<(), String> {
        self.cheat_alive(number)?;
        let victim_is_squad = self
            .try_body(number)
            .is_some_and(|body| body.team == squad::PLAYER_TEAM);
        let killer = if victim_is_squad {
            None
        } else {
            self.cheat_target().filter(|&killer| killer != number)
        };
        if let Some(before) = self.try_body(number).and_then(|body| body.health) {
            let mut after = before;
            after.apply_delta(-before.current);
            self.cheat_write_health(number, before, after);
        }
        self.retire_dead_body(number, false, killer);
        Ok(())
    }

    /// Установить характеристику НАВСЕГДА: действующее значение листа (канал A) становится `value`. Запись — тот самый общий писатель прокачки ([`apply_trait_gains`](crate::level::scene::tactical::level_up::apply_trait_gains): блок B и парные бонусы каналов A, откуда читают расчёт выстрела, взлома и лист), без потолков прокачки (`unit_inv.txt`) и без списания свободных очков. Здоровье: меняется максимум, текущее подтягивается до него.
    pub(in crate::level::scene) fn cheat_set_trait(
        &mut self,
        number: usize,
        index: usize,
        value: i32,
    ) -> Result<TraitChange, String> {
        use crate::logic::levelup;
        self.cheat_alive(number)?;
        let placement = self
            .try_body(number)
            .ok_or_else(|| Self::no_such_body(number))?;
        let before = hero_trait_values(placement)[index]
            .ok_or_else(|| format!("у {} этой характеристики нет", self.body_id(number)))?;
        let base = if index == levelup::HEALTH {
            placement.health.map_or(before, |health| health.max)
        } else {
            before
        };
        let mut gains = [0; levelup::TRAIT_COUNT];
        gains[index] = value - base;
        let placement = self
            .try_body_mut(number)
            .ok_or_else(|| Self::no_such_body(number))?;
        apply_trait_gains(placement, &gains);
        if index == levelup::HEALTH {
            self.cheat_heal(number, None)?;
        }
        self.refresh_movement_of(number);
        self.overlay.invalidate();
        let after = self
            .try_body(number)
            .and_then(|placement| hero_trait_values(placement)[index])
            .unwrap_or(value);
        Ok(TraitChange { before, after })
    }

    /// Фракция из `alignment.txt` под этим именем (регистр не важен); `player` не годится — отношение с собой не меняют.
    pub(in crate::level::scene) fn cheat_faction(&self, name: &str) -> Result<String, String> {
        let lower = name.to_lowercase();
        if lower == alignment::PLAYER_FACTION {
            return Err("player — это вы; назовите другую фракцию (factions)".to_owned());
        }
        self.world
            .alignment
            .iter()
            .find(|faction| faction.subteam.to_lowercase() == lower)
            .map(|faction| faction.subteam.clone())
            .ok_or_else(|| format!("фракции «{name}» нет в alignment.txt (factions)"))
    }

    /// Сменить отношение игрока с фракцией ТЕМ ЖЕ писателем, что скриптовый `alignment(player, X, …)` ([`ScriptWorld::set_alignment`]: обе стороны, строка в ленту, журнал для повтора на следующих картах, оповещения). Мир (не `Enemy`) дополнительно снимает пару «игрок → фракция», которую рождает убийство рядового ([`alignment::RuntimeEnemies::forgive`]); иначе враждебность после убитого бойца держалась бы.
    pub(in crate::level::scene) fn cheat_set_relation(
        &mut self,
        faction: &str,
        relation: alignment::Relation,
    ) {
        ScriptWorld::set_alignment(self, alignment::PLAYER_FACTION, faction, relation);
        if relation != alignment::Relation::Enemy {
            crate::logic::campaign::with(|campaign| {
                let runtime = campaign.enemy_detector_mut();
                runtime.forgive(alignment::PLAYER_FACTION, faction);
                runtime.forgive(faction, alignment::PLAYER_FACTION);
            });
        }
    }
}
