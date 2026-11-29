//! Бой: попадания, раны, анимации действий.

use crate::level::scene::*;

/// Потолок времени полёта куска: `tracer+140 = 2.0f`, перекрытое `sub_4EFBC0` после гранатного `10.0`.
const MEAT_FLIGHT_TIME: f32 = 2.0;

/// Какую кровь даёт попадание: решает повреждатель `sub_584D60`, а не сам факт попадания.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::level::scene) enum Bleeding {
    /// Ничего: у живой цели ни один слот урона типа «удар/энергия» не перешёл `10`.
    None,
    /// Слот 1 драйвера `sub_584C10`: два фонтана `hit_blood`.
    Fountains,
    /// Слот 0 драйвера `sub_584C60`: куски `fresh_meat` (смерть с разрывом `0x200000`).
    Gibs,
}

impl Bleeding {
    /// {ДИЗ 0x584D60} живая цель: драйвер зовётся, если у какой-то из трёх строк урона тип `1` (удар) или `3` (энергия) и очки после брони больше `10` (`(type == 1 || type == 3) && amount > 10`); смерть: разрыв — слот 0, иначе слот 1 без порога.
    pub(in crate::level::scene) fn of_hit(
        bullet: &attack::BulletResolved,
        died: bool,
        torn_apart: bool,
    ) -> Self {
        if died {
            return if torn_apart {
                Self::Gibs
            } else {
                Self::Fountains
            };
        }
        let heavy = bullet.damage.is_some_and(|block| {
            block.slots.iter().any(|slot| {
                matches!(
                    slot.damage_type,
                    crate::logic::items::DamageType::Strike
                        | crate::logic::items::DamageType::Energy
                ) && slot.scaled > 10
            })
        });
        if heavy {
            Self::Fountains
        } else {
            Self::None
        }
    }
}

impl GameScene {
    /// `sub_5BA080`: исход пули, уже решённый, ложится на пулю и кадр позже [`Self::fire_between`]:
    /// пул ОЗ, штраф характеристик, паника, эффект попадания и звук, тревога «в меня стреляли»,
    /// снятие умершего тела. Мёртвая к прилёту цель пропускается (`sub_5BA6B0` перетрассирует
    /// запись, чья цель ушла из реестра; у порта — [`Self::retire_dead_body`]).
    /// `sub_526BE0`: раны пересчитывают ЖИВЫЕ каналы точности (A\[10\]) и ловкости (A\[13\]) при КАЖДОЙ
    /// смене ОЗ. `{ДИЗ 0x526C16..0x526C8A}`:
    ///
    /// ```text
    /// 0x526c0d  cmp eax(тек.ОЗ канала A[7]), esi(макс.ОЗ записи) ; равны -> ветка полного ОЗ
    /// 0x526c27  divss xmm1, xmm0                       ; доля = ΔОЗ / макс.ОЗ
    /// 0x526c30  call 0x5b23e0 (запись: точность)       ; база из ЗАПИСИ, не из канала
    /// 0x526c3e  mulss / cvttss2si / call 0x5140d0      ; канал += trunc(база × доля)
    /// 0x526c67  call 0x514140                          ; то же ловкости (A[13])
    /// 0x526c73  (полное ОЗ) call 0x5b23e0 -> 0x5140d0  ; канал += база — а писатель
    ///                                                  ; 0x5140e8..0x514103 клампит [0, база],
    ///                                                  ; то есть ровно «поставить запись»
    /// ```
    ///
    /// Писатели `sub_5140D0`/`sub_514140` — ПРИБАВЛЕНИЕ с клампом `[0, база записи]` (`[ДИЗ
    /// 0x5140f5]`): урон шлёт ОТРИЦАТЕЛЬНОЕ Δ (`{ДИЗ 0x584f23}`), лечение положительное — каналы
    /// падают и растут пропорционально доле здоровья. Пара с [`treatment::StatPenalties`](crate::logic::treatment::StatPenalties)
    /// (`sub_526BE0` и `sub_526B50` рядом в `sub_584D60` урон, `sub_52E540` аптечка, `sub_530710`
    /// реген импланта); ловкость меняет цену шага — следом [`Self::refresh_movement_of`].
    pub(in crate::level::scene) fn wound_channels_after_health_change(
        &mut self,
        index: usize,
        delta: i32,
        after: crate::logic::health::Health,
    ) {
        // Урон (отрицательное Δ) — событие `5` шины игры: его слушают обёртки `DamageTake` активностей ИИ ({ДИЗ 0x585086..0x58509B}, жертва первой).
        if delta < 0 {
            if !self.inflight.brawl_presentation_hidden || self.in_squad_word(index) {
                self.note_damage_for_camera(index);
            }
        }
        {
            let Some(placement) = self.try_body_mut(index) else {
                return;
            };
            if (placement.accuracy.is_none() && placement.dexterity.is_none())
                || after.max <= 0
                || delta == 0
            {
                return;
            }
            let (record_accuracy, record_dexterity) =
                (placement.record_accuracy, placement.record_dexterity);
            if after.current >= after.max {
                // Полное здоровье — ровно запись (ветка 0x526c73: прибавка базы + кламп).
                placement.accuracy = Some(record_accuracy as f32);
                placement.dexterity = Some(record_dexterity);
            } else {
                // Δ-ветка: канал += trunc(база × Δ / макс), кламп [0, база].
                let share = |base: i32| -> i32 {
                    ((base as f32) * (delta as f32) / (after.max as f32)).trunc() as i32
                };
                let accuracy = placement.accuracy.unwrap_or(0.0) as i32 + share(record_accuracy);
                placement.accuracy = Some(accuracy.clamp(0, record_accuracy.max(0)) as f32);
                let dexterity = placement.dexterity.unwrap_or(0) + share(record_dexterity);
                placement.dexterity = Some(dexterity.clamp(0, record_dexterity.max(0)));
            }
        }
        self.refresh_movement_of(index);
    }

    /// Живой пересчёт движения — вес, перевес, цена шага и стартовые ОЗ хода из ТЕКУЩЕГО инвентаря и ТЕКУЩИХ каналов, теми же формулами, что строили снимок при загрузке ([`movepoints::character_movement`]). У оригинала читатели (`sub_516B20` веса, `sub_581A90` перевеса, цена шага) ходят по ЖИВЫМ каналам; снимок порта протухал при любом изменении снаряжения после загрузки (подбор, торговля, drag&drop) и при ранах (ловкость — цена шага). Зовётся там, где спрашивает оригинал: врата ходьбы, лист персонажа/прилавок (показ веса), после пересчёта ран. Базы силы/ловкости — сами каналы (раненая ловкость уже в них), бонус силы — живое поле.
    /// [`Self::refresh_movement_of`] для каждого тела реестра. Снимок движения строится вместе с телом, раньше, чем запись героя возвращает ему прокачанную силу: Кэти, поставленная `spawnz(player)` на `c_road44_1`, получала предел `22.5` вместо `63.5` и «перегруз» под курсором, пока первый приказ идти не пересчитывал вес. Зовётся на входе в уровень и после скриптовой расстановки.
    pub(in crate::level::scene) fn refresh_movement_of_everyone(&mut self) {
        let numbers: Vec<usize> = self.bodies().map(|(number, _)| number).collect();
        for number in numbers {
            self.refresh_movement_of(number);
        }
    }

    pub(in crate::level::scene) fn refresh_movement_of(&mut self, index: usize) {
        let Some(unit_inv) = self.level.unit_inv else {
            return;
        };
        // Разбор по полям: телу нужен mutable заём реестра, а весу — таблицы.
        let Self {
            level:
                LevelData {
                    item_tables,
                    item_sets,
                    ..
                },
            world: World { entities, .. },
            ..
        } = self;
        let Some(placement) = Self::body_of_mut(entities, index) else {
            return;
        };
        // Только ЛЮДИ: снимок техники строит другой конструктор (`tech_movement`, `vehicle_mp_per_hex`), пересчитывать его пешеходными формулами нельзя.
        if placement.section != Section::People {
            return;
        }
        let Some(movement) = placement.movement.as_mut() else {
            return;
        };
        let (strength, dexterity) = (
            placement.strength.unwrap_or(movement.strength),
            placement.dexterity.unwrap_or(movement.dexterity),
        );
        movement.strength = strength;
        movement.dexterity = dexterity;
        // Вес — по живому инвентарю: слот за слотом, той же `weigh_equipment_cell`.
        let mut carried_weight = 0.0f32;
        let mut unweighed_items = Vec::new();
        for slot in 0..placement.inventory.slot_count() {
            if let Some(item) = placement.inventory.slot(slot) {
                if let Some(name) = item.sys_name() {
                    movepoints::weigh_equipment_cell(
                        name,
                        item_tables,
                        item_sets,
                        &mut carried_weight,
                        &mut unweighed_items,
                    );
                }
            }
        }
        movement.carried_weight = carried_weight;
        movement.unweighed_items = unweighed_items;
        movement.max_weight = movepoints::max_weight(strength, placement.strength_bonus, &unit_inv);
        movement.overloaded = movepoints::is_overloaded(
            movement.carried_weight,
            strength,
            placement.strength_bonus,
            &unit_inv,
        );
        // ОТСТУПЛЕНИЕ: `turn_start_mp`/`mp_per_hex` остаются снимком: у оригинала их читатели тоже ходят по живым каналам (сила/ловкость), но пересчёт меняет экономику хода и калиброванные прогоны — снятие оговорки требует перекалибровки (вопрос владельцу).
    }

    pub(in crate::level::scene) fn apply_bullet_arrival(
        &mut self,
        shooter: usize,
        hit: shoot_activity::PendingHit,
        effect: &str,
    ) {
        if hit.target.is_none() {
            // Пуля, пойманная щитом (исход `5`), стекло не ломает.
            if self.shield_hit_arrived(shooter, hit.point) {
                return;
            }
            self.break_destructible_at_arrival(hit.point);
            return;
        }
        let Some(target_index) = hit.target else {
            return;
        };
        let Some(inv) = self.level.unit_inv else {
            return;
        };
        if self.is_gone(target_index) {
            return;
        }
        let Some(health) = self.try_body(target_index).and_then(|body| body.health) else {
            return;
        };
        let bullet = hit.outcome;
        let (after, died) = self.apply_bullet_damage(target_index, health, &bullet);
        let torn_apart =
            self.report_bullet_arrival(shooter, target_index, &bullet, (health, after, died), &inv);
        if bullet.hit {
            self.react_to_bullet_hit(
                shooter,
                target_index,
                &bullet,
                hit.point,
                effect,
                (died, torn_apart),
            );
        }
        if died {
            // Бит сущности, который `sub_584D60` ставит, когда ОДНО событие берёт `explosion_damage_base` очков и больше — на пулю, потому что бит ставит одно событие урона, прошедшее порог. Убийца — тело, нажавшее спуск: `sub_518BC0(victim, killer_entity)` достигается из пути урона с id стрелка, по нему `sub_5D0020` ищет сторону.
            self.retire_dead_body(target_index, torn_apart, Some(shooter));
        }
        // Рассылка `sub_5BAF80` (события `6`/`1` шины игры) зовётся НЕ здесь, а в цикле прилётов [`Self::advance_active_shot`]: грузу нужна цель АКТИВНОСТИ, а промах у порта долетает записью без цели (ранний выход выше).
    }

    /// Прилёт снаряда с радиусом: взрыв по площади в точке конца пути вместо прямого попадания ([`explosion::Blast::from_shell`]).
    /// {ДИЗ} `sub_5BA080` для любого исхода (`0..5`) зовёт слот `DamagerImp`, и все они сходятся в `sub_401760`: цель не получает отдельного прямого урона, она просто ближайшее тело в радиусе (дальность до бокса `0`, затухание `1.0`). Эффект `hit_effect` — слот 4 игрока эффектов (`sub_5BA5E0` → `sub_546EA0`): посадка на землю, как у гранаты.
    /// Щит снаряд не гасит: исход `5` взрывает его на стенке цилиндра ([`Self::shield_hit_arrived`]); разрушаемое в точке падения ломается так же, как у обычной пули.
    /// ОТСТУПЛЕНИЕ: у порта промах не катится дальше цели, точка конца пути — точка прицела (при радиусе 5-12 разброс промаха в радиус всё равно укладывается).
    pub(in crate::level::scene) fn shell_arrival(
        &mut self,
        shooter: usize,
        hit: &shoot_activity::PendingHit,
        template: explosion::Blast,
        effect: &str,
    ) {
        // Телеметрия headless-прогона, как у обычной пули ([`Self::apply_bullet_arrival`]): снаряд ДОЛЕТЕЛ; попал ли жребий — `landed`, урон взрыв считает по площади сам.
        self.note_trace(
            "shot_hit",
            Some(shooter),
            hit.target,
            format!(
                "acc={}% dist={:.1} landed={} shell",
                hit.outcome.accuracy_percent, hit.outcome.distance, hit.outcome.hit
            ),
        );
        if hit.target.is_none() {
            // Снаряд в щите взрывается на стенке блоком той же пули ([`Self::shield_hit_arrived`]).
            if self.shield_hit_arrived(shooter, hit.point) {
                return;
            }
            self.break_destructible_at_arrival(hit.point);
        }
        let blast = explosion::Blast {
            point: hit.point,
            ..template
        };
        self.detonate_blast(shooter, &blast, effect, "shell", None);
    }

    /// Прилёт без цели-сущности: пробивает первый целый разрушаемый объект вокруг точки.
    fn break_destructible_at_arrival(&mut self, hit_point: [f32; 3]) {
        // Запись без цели-сущности — `sub_5B71F0`. `sub_5BA6B0` всё равно уводит её из списка в кадр, когда часы проходят время прилёта; больше здесь ничего не происходит: каждая ветка `switch` в `sub_5BA080` принимает цель первым аргументом.
        // Кроме обхода списка, прилёт БЕЗ цели пробивает разрушаемые объекты — ветка «radius <= 0» `sub_430BD0`: трассировка оригинала видит меши объектов (исход «4» = именованный объект) и ломает их БЕЗУСЛОВНО, без проверки прочности. У порта есть и соответствующий ПЕРЕХВАТ В ПОЛЁТЕ ([`Self::fire_one_bullet`]/[`Self::fire_one_bullet_at_point`] → [`Self::destructible_mesh_hit`], «исход 4»), так что сюда пуля доходит, только если объектный меш её не поймал; объект ищется габаритом ([`objects::LevelObject::box_aabb`]) вокруг точки прилёта: точка внутри или на границе AABB первой ещё целой разрушаемой записи (включительно) — разрушить. ОТСТУПЛЕНИЕ: линия огня исход 4 не различает.
        let point = hit_point;
        let victim = self
            .objects
            .level
            .iter()
            .find(|object| {
                object.is_destructible()
                    && !self.objects.level.is_destroyed(&object.name)
                    && object.box_aabb().is_some_and(|(low, high)| {
                        (0..3).all(|axis| low[axis] <= point[axis] && point[axis] <= high[axis])
                    })
            })
            .map(|object| object.name.clone());
        if let Some(name) = victim {
            self.destroy_object(&name, "bullet", Some(point));
        }
    }

    /// Урон пули: пул ОЗ, штраф характеристик, режим «бога», раны. Возвращает (стало, умер).
    pub(in crate::level::scene) fn apply_bullet_damage(
        &mut self,
        target_index: usize,
        health: crate::logic::health::Health,
        bullet: &attack::BulletResolved,
    ) -> (crate::logic::health::Health, bool) {
        let lost = bullet.damage.map_or(0, |block| block.health_lost);
        let mut after = health;
        after.apply_delta(-lost);
        // Режим «бога» ([`Self::god_floor`]): зажим ПОСЛЕ обычного применения — урон считается честно, зажимает только итог.
        self.god_floor(target_index, &mut after);
        let died = after.is_dead();
        if let Some(block) = bullet.damage {
            self.apply_shock_and_electric(target_index, &block, died);
            self.announce_damage(target_index, &block);
        }
        if let Some(body) = self.try_body_mut(target_index) {
            // Штраф характеристик двигается с КАЖДЫМ изменением здоровья (`sub_526B50`).
            body.stat_penalties
                .after_health_change(after.current - health.current, after);
            body.health = Some(after);
        }
        // Раны — в ЖИВЫЕ каналы (`sub_526BE0`, рядом с `sub_526B50` у оригинала): точность/ловкость падают долей потерянного здоровья.
        self.wound_channels_after_health_change(
            target_index,
            after.current - health.current,
            after,
        );
        (after, died)
    }

    /// Шок и электричество блока бьют не по HP: очки хода и канал точности тела ({ПСК sub_5844B0}); у убитого тела пулы не трогаются.
    fn apply_shock_and_electric(
        &mut self,
        target: usize,
        block: &damage::BlockOutcome,
        died: bool,
    ) {
        self.apply_stun(target, block.shock(), block.electric(), died);
    }

    /// Очки `shock`/`electric`, уже после сопротивления, — в очки хода и канал точности тела (ветки `sub_5844B0`); общий хвост пули и взрыва (тот же визитор `sub_584D60`). У убитого пулы не трогаются.
    pub(in crate::level::scene) fn apply_stun(
        &mut self,
        target: usize,
        shock: i32,
        electric: i32,
        died: bool,
    ) {
        if died || (shock == 0 && electric == 0) {
            return;
        }
        let in_combat = self.world.combat.current;
        let Some(body) = self.try_body_mut(target) else {
            return;
        };
        let (mp_before, accuracy_before) = (body.current_mp, body.effective_accuracy());
        if shock != 0 {
            body.take_shock(shock, in_combat);
        }
        if electric != 0 {
            body.take_electric(electric, in_combat);
        }
        let (mp_after, accuracy_after) = (body.current_mp, body.effective_accuracy());
        self.note_trace(
            "stun",
            None,
            Some(target),
            format!(
                "shock={shock} electric={electric} mp {mp_before:?} -> {mp_after:?} accuracy {accuracy_before:.0} -> {accuracy_after:.0}"
            ),
        );
    }

    /// Строка ленты `aiu_entity_damaged` («%s: Повреждение %s») {ПСК sub_5299B0}: имя тела и список « N(тип)» по слотам блока, пары одного типа сложены; пустой список строки не даёт.
    /// Для ВСЕХ тел, не только техники. Печатается при бите `4` флагов damager, писатель которого не найден: порт считает бит взведённым для пуль {ВЫВ}.
    fn announce_damage(&mut self, target: usize, block: &damage::BlockOutcome) {
        self.announce_damage_pairs(target, &block.reported());
    }

    /// Та же строка по готовому списку пар `(очки, вид)`: общая для пули и для взрыва (взрыв идёт тем же путём урона, `sub_401760` → слот 1 `DSBridge`).
    pub(in crate::level::scene) fn announce_damage_pairs(
        &mut self,
        target: usize,
        pairs: &[(i32, crate::logic::items::DamageType)],
    ) {
        if pairs.is_empty() {
            return;
        }
        let Some(placement) = self.try_body(target) else {
            return;
        };
        let name = if placement.display_name.trim().is_empty() {
            placement.sys_name.clone()
        } else {
            placement.display_name.clone()
        };
        let list: String = pairs
            .iter()
            .map(|&(amount, kind)| {
                format!(
                    " {amount}({})",
                    self.level.strings.get(damage::short_name_key(kind))
                )
            })
            .collect();
        let line = crate::data::str_res::format2(
            self.level.strings.get("aiu_entity_damaged"),
            &name,
            &list,
        );
        self.post_message(line);
    }

    /// Телеметрия и лог прилёта пули; возвращает, разорвано ли тело на части.
    fn report_bullet_arrival(
        &mut self,
        shooter: usize,
        target_index: usize,
        bullet: &attack::BulletResolved,
        (health, after, died): (
            crate::logic::health::Health,
            crate::logic::health::Health,
            bool,
        ),
        inv: &unit_inv::UnitInv,
    ) -> bool {
        // Телеметрия headless-прогона: пуля ДОЛЕТЕЛА (попала или прошла мимо). acc/roll/dist едут на самой пуле ([`attack::BulletResolved`]) — состояние менеджера `+0x58` оригинала.
        let roll_note = bullet
            .roll
            .map_or("certain".to_owned(), |roll| format!("roll {roll:.3}"));
        self.note_trace(
            "shot_hit",
            Some(shooter),
            Some(target_index),
            format!(
                "acc={}% {roll_note} dist={:.1} landed={} zone={:?} hp={} -> {}{}",
                bullet.accuracy_percent,
                bullet.distance,
                bullet.hit,
                bullet.zone,
                health.current,
                after.current,
                if died { " DEAD" } else { "" }
            ),
        );
        // Разрыв на части (`tears_the_body_apart`, бит `0x200000`) считается ДО печати, чтобы владелец видел его в той же строке, что и смерть.
        let torn_apart = died
            && bullet
                .damage
                .is_some_and(|block| damage::tears_the_body_apart(block.total, inv));
        let damage_note = bullet.damage.map_or(String::new(), |block| {
            // `тип(до->после)`: база — колонки таблиц, «после» — то, что прошло броню и фаллофф; на равенстве броня цели против этого слота не сыграла.
            let slots: Vec<String> = block
                .slots
                .iter()
                .map(|slot| format!("{:?}({}->{})", slot.damage_type, slot.base, slot.scaled))
                .collect();
            format!(", dmg [{} -> hp -{}]", slots.join(" + "), block.health_lost)
        });
        // Телеметрия headless-прогона: урон попадания по слотам (тип, база, после брони) — полигон (`tests/arena`) сводит его по видам.
        if bullet.hit {
            self.note_trace(
                "shot_damage",
                Some(shooter),
                Some(target_index),
                damage_note.trim_start_matches(", ").to_owned(),
            );
        }
        if bullet.hit {
            eprintln!(
                "kdrport level {}: HIT {shooter} -> {target_index}: acc {}% {}{}, zone {:?}, \
                 hp {} -> {}{}",
                self.level.name,
                bullet.accuracy_percent,
                roll_note,
                damage_note,
                bullet.zone,
                health.current,
                after.current,
                if died {
                    if torn_apart {
                        ", DEAD (torn apart)"
                    } else {
                        ", DEAD"
                    }
                } else {
                    ""
                },
            );
        } else {
            eprintln!(
                "kdrport level {}: MISS {shooter} -> {target_index}: acc {}% vs {}, zone -",
                self.level.name, bullet.accuracy_percent, roll_note,
            );
        }
        torn_apart
    }

    /// Реакции на попавшую пулю: крики, эффекты в точке попадания, клип ранения.
    fn react_to_bullet_hit(
        &mut self,
        shooter: usize,
        target_index: usize,
        bullet: &attack::BulletResolved,
        hit_point: [f32; 3],
        effect: &str,
        (died, torn_apart): (bool, bool),
    ) {
        // Ветка `v41 == 1` дамагера `sub_584D60` — выстрел В ГОЛОВУ (коды зон `sub_537790`: 1=голова, 2=корпус, 3=руки, 4=ноги; та же нумерация у порта, `hit_zone::zone_code`). Жертве уходит код `39` «critical hurt» (`{ПСК 0x584D60: sub_518BA0(a2, 0x27, 0)}`), стрелявшему — код `38` «lucky strike» с жертвой в грузе (`[0x584D6E: sub_518BA0(shooter, 0x26, &victim)]`); гейт враждебности цели — в самом обработчике ([`Self::human_sound_strategy`]). Обе рассылки ДО стратегии смерти: ветка `39`/`38` у оригинала стоит раньше хвоста с `sub_518BC0`.
        if bullet.zone == Some(damage::HitZone::Head) {
            self.dispatch_entity_event(target_index, EntityEvent::from_raw(39), EventArg::None);
            self.dispatch_entity_event(
                shooter,
                EntityEvent::from_raw(38),
                EventArg::Target { body: target_index },
            );
        }
        // Попадание БОЛЬШЕ не паникует тело (решение владельца): прежняя дверь `roll_panic` по попаданию снята — оригинал оценивает панику ТОЛЬКО в начале хода узла (`sub_5AD060` из `AiSide::panic_gate`).
        if let Some(impact) = self
            .try_body(target_index)
            .map(|placement| placement.position)
        {
            self.bullet_impact_effects(
                shooter,
                target_index,
                hit_point,
                effect,
                impact,
                Bleeding::of_hit(bullet, died, torn_apart),
            );
        }
        // Ранения («когда в персонажа попадают — фигурка стоит без движения»): повреждатель `sub_584D60` пихает ЖЕРТВЕ код `4` (или `7` при сумме физ. слотов урона более 40, [`damage::hit_reaction`]) через слот 6 сущности (`[0x584E9E..0x584EB5]`) — тот же переводчик `sub_545CF0`, чью таблицу разбирает [`shoot_activity::anim_action`]: 4 → `Action::Hurt`, 7 → `Action::Fall`. Жребий варианта клипа крутится ЗДЕСЬ ([`Self::note_action_played`], как у выстрела), пуш уезжает последним в [`Self::take_character_pushes`]. Это НЕ очередь активностей — прямой заказ клипа поверх текущего движения.
        // ОТСТУПЛЕНИЕ: смертельное попадание клип ранения не заказывает: у оригинала пихаются ОБА кода (4/7 от повреждателя и 3 от стратегии гибели), в один кадр выигрывает поздний код 3 (`Death`), порт поздний не дублирует. Гейт бита `0x10` повреждателя у оригинала не дочитан — для пуль заказ безусловен.
        if !died {
            let action = if bullet.reaction == Some(damage::HitReaction::Heavy) {
                Action::Fall
            } else {
                Action::Hurt
            };
            let clip = self.note_action_played(target_index, action);
            if !self.inflight.brawl_presentation_hidden {
                self.outbox.hit = Some(ClipOrder {
                    body: target_index,
                    action,
                    clip,
                });
            }
        }
    }

    /// Звук и эффекты попадания по живому телу, кровь повреждателя, тревога соседей.
    pub(in crate::level::scene) fn bullet_impact_effects(
        &mut self,
        shooter: usize,
        target_index: usize,
        hit_point: [f32; 3],
        effect: &str,
        impact: [f32; 3],
        bleeding: Bleeding,
    ) {
        self.play_effect_sound(effect, impact);
        // `sub_5BA080` играет эффект по имени `sub_5B9D60`
        // ([`effects::ShotEffects::name_for`]): 2/3/4 — `hit_effect` патрона, 5 —
        // `"hit_shield"`, 0/1 — ничего; пустое имя `sub_5BA080` не играет. Здесь, а не в
        // `fire_between` — в момент ПРИЛЁТА (`sub_5BA6B0` → `sub_5BA080`).
        // По живому телу — двухточечный маршрут `sub_5BA440` → `sub_546DD0` → `sub_49BF30`
        // (в `{6,18,19,20,26,28,31,42}` фонтаны 26 и декали 31), не `sub_49F010`; у техники
        // имя — `hit_effect` строки (`sub_537B60`, `sub_537840` = запись+168; {ДАН} у 47/59
        // `tech.txt` пуст).
        let target_is_tech = self
            .try_body(target_index)
            .is_some_and(|placement| placement.is_tech || placement.is_robot);
        // {ДИЗ sub_5BA440} слот 2 `EffectPlayer` получает СТРЕЛКА (`sub_5BA230` передаёт в него тот же `a2`, от которого строит луч `sub_5BDCA0`) и берёт имена эффектов у его оружия; безоружный стрелок-техника (`*(a2+20)`) — у своей строки `tech.txt` (+168/+232 — её `hit_effect`/`trace_effect`). Эффект, таким образом, один на выстрел и не зависит от того, кого он задел: у техники-СТРЕЛКА он уже приходит в `effect` (`items::hit_effect_at_impact`). Прежний код подменял его `hit_effect` строки ЖЕРТВЫ-техники: по танку `hit_huge_g_explosion` (взрыв с выжженной декалью) играл на каждую пулю любого стрелка.
        let system = effects::ShotEffects::name_for(effects::OUTCOME_HIT_ENTITY, effect).to_owned();
        let victim = hit_point;
        if !system.is_empty() {
            self.play_effect_sound(&system, impact);
            self.play_body_hit_effect(&system, victim, impact);
        }
        // Кровь — не безусловна: повреждатель `sub_584D60` зовёт драйвер цели ТОЛЬКО по двум поводам ({ДИЗ 0x584D60}: слот 1 при первой же строке урона типа 1/3 больше 10 у живой цели или при смерти без разрыва, слот 0 при смерти с разрывом `0x200000`). У техники драйвера нет (`GroundHumanDriver`: оба слота `nullsub`).
        if !target_is_tech && !self.inflight.brawl_presentation_hidden {
            let eye = self
                .entity_world_position(shooter)
                .map_or(victim, |position| {
                    let crouching = self
                        .try_body(shooter)
                        .is_some_and(|body| body.stance == movepoints::Stance::Crouch);
                    [
                        position[0],
                        position[1],
                        vision::eye_height(position[2], crouching),
                    ]
                });
            let ground = self.ground_z_at(impact);
            let meat_to = [impact[0], impact[1], ground + 1.0];
            match bleeding {
                Bleeding::None => {}
                Bleeding::Fountains => self.play_blood_fountains(eye, meat_to),
                Bleeding::Gibs => self.play_gibs(eye, meat_to),
            }
        }
        // «В меня стреляли» — `sub_5A44A0` срабатывает на событие УРОНА, поэтому нужна долетевшая пуля. Убивающий выстрел всё равно тревожит соседей.
        self.note_shot_landed(shooter, impact, Some(target_index));
        // И событие `5` наблюдателя `CivilianNode` — ДРУГОЕ событие с другим охватом (`sub_598AB0` срабатывает только для тела, которое задело).
        self.note_civilian_hit(shooter, target_index);
    }

    /// ≙ `sub_584C10` → `sub_546F10`: ДВА фонтана `hit_blood` через `sub_49CE60` без посадки на землю. Начало обоих — жертва (`z + 1.0`); направление первого — на точку начала луча выстрела, второго — зеркально за жертву (`2*to - from`) {ДИЗ 0x546F10: первая тройка `ShootSmokeEffect` (`sub_4EB700`) — аргумент `a4` = жертва, вторая — `a3`}.
    /// `from` — начало луча (`driver+20`, `sub_584980`: `a4 + 12`); порт знает не дуло, а глаза стрелка ({ВЫВ}).
    fn play_blood_fountains(&mut self, from: [f32; 3], to: [f32; 3]) {
        let clock = self.world.clock_seconds;
        let mirrored = [
            2.0 * to[0] - from[0],
            2.0 * to[1] - from[1],
            2.0 * to[2] - from[2],
        ];
        for aim in [from, mirrored] {
            self.audio.effects.play_ground(
                &self.audio.effect_table,
                effects::HIT_BLOOD,
                to,
                aim,
                to[2],
                clock,
            );
        }
    }

    /// ≙ `sub_584C60` → `sub_547130` → `sub_49E780`: пятнадцать кусков `fresh_meat`, каждый летит гранатной параболой `sub_40DA40` (потолок времени `2.0`) от жертвы вдоль случайного луча ({ДИЗ 0x4EFBC0}); путь считает сцена, потому что ему нужен уровень.
    fn play_gibs(&mut self, from: [f32; 3], to: [f32; 3]) {
        let bounce = self.level.unit_inv.map_or(1, |inv| inv.grenade_max_bounce);
        let aims = self.audio.effects.meat_aims(from, to);
        let tracks: Vec<crate::level::particles::MeatTrack> = aims
            .into_iter()
            .map(|aim| crate::level::particles::MeatTrack {
                nodes: self.throw_flight(to, aim, bounce, MEAT_FLIGHT_TIME).nodes,
            })
            .collect();
        let clock = self.world.clock_seconds;
        self.audio
            .effects
            .play_fresh_meat(&self.audio.effect_table, from, to, tracks, clock);
    }

    /// Ячейка действия у ТЕХНИКИ: у машины нет блоков стоек ([`Self::body_pools`] пуст), её семь ячеек `vehicle.txt` лежат только в слепке загрузки рисуемого тела. Без этого длина клипа машины была нулём, и вся очередь выстрела (поднять ствол, отдача, возврат) проигрывалась за один кадр — виден был только последний заказ.
    /// {ВЫВ} Пустой срез — тело не рисуется или ячейка пуста; действия без своей ячейки отдают `Stay`, как `StancePools::cell`.
    pub(in crate::level::scene) fn machine_cell(
        &self,
        body: usize,
        action: Action,
    ) -> &[Arc<Clip>] {
        let Some(character) = self
            .drawn_body(body)
            .and_then(|drawn| self.world.prepared.characters.get(drawn))
        else {
            return &[];
        };
        match action {
            Action::Shoot => &character.shoot_clip_pool,
            Action::ShootRecoil => &character.shoot_recoil_clip_pool,
            Action::Walk => &character.walk_clip_pool,
            Action::Run => &character.run_clip_pool,
            Action::Turn => &character.turn_clip_pool,
            Action::Lazy => &character.lazy_clip_pool,
            Action::Hurt => &character.hurt_clip_pool,
            Action::Fall => &character.fall_clip_pool,
            Action::Death => &character.death_clip_pool,
            _ => &character.clip_pool,
        }
    }

    /// Ячейка `(стойка, класс, действие)` с тем же пустым фолбэком в `Stay`, каким играет инстанс (`crate::level::skin_pass::Instance::pool_for`). Пустой срез — у тела нет пулов вовсе; иначе всегда непуст.
    pub(in crate::level::scene) fn anim_action_pool(
        &self,
        body: usize,
        action: Action,
    ) -> &[Arc<Clip>] {
        let Some(pools) = self.body_pools(body) else {
            let own = self.machine_cell(body, action);
            return if own.is_empty() {
                self.machine_cell(body, Action::Stay)
            } else {
                own
            };
        };
        let stance = self
            .try_body(body)
            .map_or(movepoints::Stance::SimpleStand, |placement| {
                placement.stance
            });
        let block = pools.for_stance(stance);
        let pool = match action {
            Action::Shoot => &block.shoot,
            Action::ShootRecoil => &block.shoot_recoil,
            Action::Walk => &block.walk,
            Action::Run => &block.run,
            Action::Turn => &block.turn,
            Action::Lazy => &block.lazy,
            // Остальные строки падают на `Stay`, ровно как сделает `crate::level::skin_pass::Instance::pool_for`.
            _ => &block.stay,
        };
        if pool.is_empty() {
            &block.stay
        } else {
            pool
        }
    }

    /// Длительность КОНКРЕТНОГО варианта клипа действия — той, которой меряется дедлайн активности (ветка `Play` в [`Self::advance_active_shot`]), когда жребий записи уже выбрал вариант ([`Self::note_action_played`]). `anispeed` — тот же обратный масштаб, что в [`Self::anim_seconds`].
    pub(in crate::level::scene) fn anim_seconds_for_clip(
        &self,
        body: usize,
        action: Action,
        clip: usize,
    ) -> f32 {
        self.anim_action_pool(body, action)
            .get(clip)
            .map_or(0.0, |clip| clip.duration() / self.world.anispeed)
    }

    /// Сколько играет клип тела для `action`, в немасштабированных секундах уровня. Эталон «сколько играет действие» — [`Self::anim_seconds_for_clip`] по выбранному варианту; эта функция остаётся для мест без заказа варианта (двери, пустые ячейки) и отвечает первой ячейкой пула по правилу «любой клип пула равнодостоин» (`PopulationPlacement::walk_speed`). ОТСТУПЛЕНИЕ: оригинал возвращает длину реально запущенного клипа.
    pub(in crate::level::scene) fn anim_seconds(&self, body: usize, action: Action) -> f32 {
        self.anim_action_pool(body, action)
            .first()
            .map_or(0.0, |clip| clip.duration() / self.world.anispeed)
    }

    /// Поглощает `CharacterOutbox::shot`: `Some((index, action, clip))` ровно на один кадр, когда активность стрельбы запросила клип, иначе `None`. Тот же разовый пуш, что [`Self::take_stopped_movement_action`], в тот же `crate::level::gpu::GpuLevel::set_character_action_clip_override`. На этой строке держится симптом: без неё стреляющее тело играет idle-пул, и игрок не видит, кто стрелял. Вариант клипа едет ВНУТРИ заказа: выбран (и записан в реестр) в момент заказа тем же жребием, каким отмерен дедлайн активности.
    pub fn take_shot_action(&mut self) -> Option<(usize, Action, Option<usize>)> {
        self.outbox.shot.take().map(ClipOrder::into_tuple)
    }

    /// Поглощает `CharacterOutbox::throw` — близнец [`Self::take_shot_action`] для клипов `ThrowActivity` (коды 12/13 `sub_5BC750`).
    pub fn take_throw_action(&mut self) -> Option<(usize, Action, Option<usize>)> {
        self.outbox.throw.take().map(ClipOrder::into_tuple)
    }
}
