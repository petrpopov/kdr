//! Мост к ИИ и гражданским: цели, маршруты, патрули, оружие.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

/// Радиус диска запасного хода «подойдем поближе»: `sub_5B47D0(клетка тела, 6, ...)` — `push 6` у всех четырёх вызывающих {ПСК `sub_5A00D0`, `sub_5A5B10`, `sub_5A9000`, `sub_5AB170`}.
const APPROACH_DISC_RADIUS: i32 = 6;

/// Итог [`GameScene::ai_approach_plan`]: маршруты, а не клетки, — пустой маршрут у движка значит «фаза 3».
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::level::scene) enum ApproachPlan {
    /// Нет сетки или тела.
    Nowhere,
    /// Волна упёрлась во врага: половина маршрута к клетке упора (может быть пустой — тело уже стоит на ней).
    Enemy(Vec<usize>),
    /// Ни в кого не упёрлась: маршрут к КАЖДОЙ достигнутой клетке диска; ход выбирает одну жребием.
    Disc(Vec<Vec<usize>>),
}

/// Куда ведёт подход, до построения маршрутов ([`GameScene::approach_goal`]).
enum ApproachGoal {
    Nowhere,
    /// Клетка, откуда волна упёрлась во врага.
    Enemy(usize),
    /// Достигнутые клетки диска вокруг тела.
    Disc(Vec<usize>),
}

impl ApproachPlan {
    /// Найдёт ли подход непустой маршрут хоть при каком жребии. Рантайм спрашивает [`GameScene::ai_approach_has_route`] без построения маршрутов; этот метод — эталон для теста на их согласие.
    #[must_use]
    #[cfg_attr(not(test), expect(dead_code, reason = "эталон для теста"))]
    pub(in crate::level::scene) fn has_route(&self) -> bool {
        match self {
            Self::Nowhere => false,
            Self::Enemy(path) => !path.is_empty(),
            Self::Disc(routes) => routes.iter().any(|route| !route.is_empty()),
        }
    }
}

impl GameScene {
    /// Враг, в которого стреляло бы тело, — БЛИЖАЙШЕЕ враждебное тело из видимых сейчас.
    /// ⚠️ «Ближайший» — собственное правило порта: оригинал выбирает через `EnemyComparator` (vtable `0x695B94`) и сестёр `*WeaponComparator`, ни один не прочитан, что они взвешивают (дистанция, здоровье, угроза, укрытие), неизвестно; дистанция среди них точно есть.
    /// Вопрос враждебности один — `sub_5767A0` ([`Self::hostile_between`], ключ стороны: `4` → литерал `"player"`, `2`/`8` → подкоманда из контекста). Прежний предикат порта по ДВУМ подкомандам без сторон снят: у оригинала его нет, и он не видел во взломанном дроне цели — сторона дрона уже `4` (ключ `"player"`),
    /// а подкоманда либо чужая (`"police"`), либо стёрта дверью (`{ДИЗ 0x528979}`); поэтому полиция целилась в бывшего дрона лишь через групповое зрение ([`Self::group_visible_hostiles`]), где предикат был правильным.
    #[must_use]
    pub(in crate::level::scene) fn ai_target_for(&self, body: usize) -> Option<usize> {
        let visible = self.ai_visible_hostiles(body)?;
        self.ai_nearest_of(body, visible)
    }

    /// Видимые телом `body` враги в порядке обхода тел (`None` — нет сетки/тела/позы). Один запрос видимости: дорогая трасса окклюзии; `sense` зовёт его раз на тело и кормит им и цель, и «подойдем поближе».
    #[must_use]
    pub(in crate::level::scene) fn ai_visible_hostiles(&self, body: usize) -> Option<Vec<usize>> {
        self.try_body(body)?;
        self.visible_bodies_matching(body, |other| self.hostile_between(body, other))
    }

    /// Ближайший к `body` из `visible` ([`Self::ai_target_for`]); при равенстве — первый в порядке `visible`.
    #[must_use]
    pub(in crate::level::scene) fn ai_nearest_of(
        &self,
        body: usize,
        visible: Vec<usize>,
    ) -> Option<usize> {
        let observer = self.try_body(body)?;
        visible.into_iter().min_by(|&a, &b| {
            let distance = |index: usize| {
                self.try_body(index).map_or(f32::MAX, |p| {
                    Vec3::from_array(p.position)
                        .distance_squared(Vec3::from_array(observer.position))
                })
            };
            distance(a)
                .partial_cmp(&distance(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    /// Оружие, из которого стреляет `body`, любой вид тела. ≙ `sub_516A10(storage, 1)`: оружие человека — его АКТИВНЫЙ предмет, если это оружие, а не то, что в руках. `EntityShootManager` (`sub_5AE2E0`) открывается `0x5AE327 push 1` / `0x5AE332 call 0x516A10` {ДИЗ}, так же перезарядка (`sub_566AD0`), три `Switch2*shot` и звук оружия.
    /// Пока флаг быстрого доступа опущен, `sub_516A10` возвращает сам слот 3 — руки для каждого ИИ-тела и игрока, не нажимавшего `B`, поэтому старое чтение казалось верным.
    /// Активный НЕ-оружие отвечает `None`, `Self::fire_between` отказывает выстрел сразу, как ранний `return` оригинала на нуле — это замысел, не край: у `AttackCursorMgr` (`sub_571250`) третья ветка печатает `gf_not_for_attack` именно для этого состояния.
    /// Орудие машины — её строка `tech.txt` ([`crate::logic::people::TechInfo::as_weapon`]; там дизассемблер: движок читает их разными слотами vtable, ответ машины побеждает). Патроны у машины `None` не пробел: базовый слот урона берёт ТИП из патрона ([`crate::logic::damage::shot_slots`]), а строка `tech.txt` задаёт свой тип в самой ячейке урона (`41,shock`).
    /// Все боевые пути идут здесь — машина стреляет везде или нигде (свойство, которое прогоны `r4`/`r5` ломали по разу на вызывающем). Ассоциированная функция по двум нужным ПОЛЯМ, а не метод `&self`: вызывающий держит оружие и достаёт `self.world.rng` — borrow checker делит заимствования полей, не `self` целиком.
    #[must_use]
    pub(in crate::level::scene) fn body_weapon<'a>(
        placement: &'a PopulationPlacement,
        tables: &'a ItemTables,
    ) -> Option<(
        &'a crate::logic::items::WeaponInfo,
        Option<&'a crate::logic::items::AmmoInfo>,
    )> {
        if placement.is_vehicle {
            return placement.tech_weapon.as_ref().map(|weapon| (weapon, None));
        }
        let (slot, _rounds) = Self::active_weapon_slot_of(placement, tables)?;
        let item = placement.inventory.slot(slot)?;
        Some((item.weapon(tables)?, item.ammo(tables)))
    }

    /// `attack::Target::from_rear`, вычисленный, а не зашитый. Предикат — `sub_584B90`, [`crate::logic::facing::is_from_rear`] (дизассемблер в доке). Шов добавляет два преобразования, которые точка выстрела должна сделать верно, а проверить некому:
    /// * курс цели хранится в ГРАДУСАХ в [`PopulationPlacement::facing_degrees`], а [`crate::logic::facing`] везде в радианах;
    /// * направление идёт ДУЛО → ПРИЦЕЛ (как летит выстрел, не обратно к стрелку) и НОРМИРОВАНО: член предиката `z * z` безмасштабен только для единичного вектора.
    ///   Пока был литерал `false`, колонка `rear_amplify` из `armors.txt` ни разу не участвовала в выстреле живой игры.
    #[must_use]
    pub(in crate::level::scene) fn shot_from_rear(
        target_facing_degrees: f32,
        muzzle: Vec3,
        aim: Vec3,
    ) -> bool {
        facing::is_from_rear(
            target_facing_degrees.to_radians(),
            (aim - muzzle).normalize_or_zero(),
        )
    }

    /// Отказ линии огня по паре ещё держится ([`CombatInFlight::line_refusals`]).
    #[must_use]
    pub(in crate::level::scene) fn ai_line_refused(&self, body: usize, target: usize) -> bool {
        let (Some(shooter), Some(victim)) = (self.try_body(body), self.try_body(target)) else {
            return false;
        };
        self.inflight.line_refusals.iter().any(|refusal| {
            refusal.shooter == body
                && refusal.target == target
                && refusal.still_holds(shooter.position, victim.position)
        })
    }

    /// Развилка синхронного отказа фабрики у ходячих людей {ПСК `sub_5A00D0`, `sub_5A5B10`, ветка `sub_5B71A0 == 0`}: `sub_527160(тело, цель) != 0 || sub_5B56C0(тело, sub_5B5280(тело)) <= 2` — фаза `3`. Урон — [`Self::ai_damage_at`]; клетки на текущие ОД — [`ai_node::mp_radius_hexes`] (`sub_5B56C0` делит на цену гекса `sub_516510`).
    #[must_use]
    pub(in crate::level::scene) fn ai_refused_shot_ends_turn(
        &self,
        body: usize,
        target: usize,
    ) -> bool {
        let Some(placement) = self.try_body(body) else {
            return true;
        };
        let mp_per_hex = placement
            .movement
            .as_ref()
            .map_or(0, |movement| movement.mp_per_hex);
        self.ai_damage_at(body, target) != 0
            || ai_node::mp_radius_hexes(placement.current_mp.unwrap_or(0), mp_per_hex) <= 2
    }

    /// Может ли `body` выстрелить в `target` СЕЙЧАС — выстрел, на который хватает ОД и патронов. Это [`crate::logic::ai_node::Inputs::aimed_at_target`]. Обработчик оригинала доворачивает тело на цель за несколько кадров и затем стреляет; восстановленного шага доворота для ИИ у порта нет, «прицелен» значит «гейты фабрики не откажут».
    /// Линии огня в самом вопросе нет — ставить обратно нельзя: прежняя редакция ходила лучом «глаза → глаза» через [`shot::line_of_fire`] и отвечала «нет» на геометрию между телами. У оригинала предпроверки ПЕРЕД фабрикой нет: после доворота на 6° фабрика `sub_5B71A0` ставит выстрел ВСЕГДА (отказы — «нет оружия/патронов» и цена хода),
    /// а линию спрашивает ПЕРВАЯ пуля очереди внутри активности (`sub_5BA230` → `sub_5BDCA0` → `sub_5B9540`; у порта [`Self::fire_one_bullet`]): отказ обрывает очередь без трат. Дверь перед фабрикой кормила баг «Лорис не стреляет, топчется»: обе клетки `patrol_prefers` вне дальности → отход, линия через стену комнаты → отказ, «подойдём поближе» → снова отход.
    /// Отказ первой пули запоминается ([`CombatInFlight::line_refusals`]) и держится, пока тела не сдвинулись: это ветка узла «нет линии огня - добавляем врага в список игнорирования», без неё ИИ стрелял бы в ту же стену без конца. Линия остаётся ещё подсказкой выбора позиции (`sub_5B6130` ≙ [`Self::ai_position_suitable`]).
    #[must_use]
    pub(in crate::level::scene) fn ai_can_fire(&self, body: usize, target: usize) -> bool {
        let (Some(shooter), Some(victim)) = (self.try_body(body), self.try_body(target)) else {
            return false;
        };
        // Первая пуля очереди уже отказала по линии стрельбы (стена) — узел не стреляет в ту же стену, пока тела не сдвинулись: у оригинала это ветка «нет линии огня - добавляем врага в список игнорирования».
        if self.ai_line_refused(body, target) {
            return false;
        }
        let Some((weapon, _ammo)) = Self::body_weapon(shooter, &self.level.item_tables) else {
            return false;
        };
        // Цена выстрела. Три человеческих класса бросают режим огня ПЕРЕД фабрикой (`sub_5B6CA0` → `sub_5B71A0`), и проверки ОД до броска у оригинала нет: здесь — самый дешёвый режим, который бросок может дать (ни один не по карману — не выстрелит при любом броске). Выпал неподъёмный — откажет сам выстрел (`Self::fire_between`), как фабрика.
        // Остальные (мирные с оружием, техника) режим не бросают: цена в режиме, на котором тело стоит.
        let cost = if matches!(
            shooter.behaviour,
            ai_table::Behaviour::Fixed | ai_table::Behaviour::Patrol | ai_table::Behaviour::Assault
        ) && !shooter.is_vehicle
        {
            [
                accuracy::FireMode::Aimed,
                accuracy::FireMode::Snapshot,
                accuracy::FireMode::Autoshot,
            ]
            .into_iter()
            .map(|mode| shot::mp_cost(weapon, mode, &self.level.unit_inv_extra()))
            .min()
            .unwrap_or(i32::MAX)
        } else {
            shot::mp_cost(weapon, shooter.fire_mode, &self.level.unit_inv_extra())
        };
        if cost > shooter.current_mp.unwrap_or(0) {
            return false;
        }
        // Пустой магазин — первый отказ `sub_5BA800`: без проверки ИИ выбирал бы выстрел, который `Self::fire_between` отклоняет, и тратил на это весь ход.
        if !shot::has_rounds(self.loaded_rounds_of(body)) {
            return false;
        }
        // Дальность машины — третий отказ `sub_5283B0` (код `4`): ИИ не выбирает выстрел, который фабрика `sub_5B7360` отклонит.
        if Self::machine_out_of_reach(shooter, victim.position) {
            return false;
        }
        // «Прицелен» = фабрика пропустит; тела на линии и геометрия — не часть вопроса (док выше): линию спрашивает первая пуля очереди, а её отказ запоминается выше.
        true
    }

    /// Смена стойки по просьбе ИИ — общее тело `sub_5B6D30` («сесть»), `sub_5B6D80` («встать») и осанки штурмовика. Обе обёртки сперва берут у сущности ЧЕЛОВЕКА слотом 5 (`call [vt+0x14]`) и на нуле ничего не делают; у машины этот слот отвечает нулём:
    /// `{ДИЗ}` `VehicleEntity` (vtable `0x69017C`) слот 5 = `sub_4ED350` (`return 0`), у `HumanEntity` (`0x690134`) — `sub_514BB0` (`return this`). Тот же вопрос `sub_5B60F0` порт уже отвечает «техника не сидит» ([`crate::logic::ai_turn::Sensed::is_sitting`]).
    /// Без этой проверки ветка завершения стационарного листа сажала ДРОНА (`patroltech` ведёт этот лист): шаг на корточках стоил ему 12 ОД вместо 2, радиус выбора клетки падал до одной, и дрон на `redhot` полз к игроку по клетке за ход (лог 2026-10-09 16-08-29). `true` — стойка сменилась.
    pub(in crate::level::scene) fn ai_set_human_stance(
        &mut self,
        body: usize,
        stance: movepoints::Stance,
    ) -> bool {
        if self
            .try_body(body)
            .is_none_or(|placement| placement.is_vehicle)
        {
            return false;
        }
        self.set_stance(body, stance)
            .is_some_and(|change| change.changed)
    }

    /// Машина `body` не достаёт `target` — отказ `sub_5283B0` с кодом `4` ([`Self::machine_out_of_reach`]). Отдельно от [`Self::ai_can_fire`]: у техники этот отказ сдаёт ход, а не поднимает прерывание «нет линии огня» ([`crate::logic::ai_turn::Sensed::out_of_reach`]).
    #[must_use]
    pub(in crate::level::scene) fn ai_out_of_reach(&self, body: usize, target: usize) -> bool {
        let (Some(shooter), Some(victim)) = (self.try_body(body), self.try_body(target)) else {
            return false;
        };
        Self::machine_out_of_reach(shooter, victim.position)
    }

    /// Куда идёт «подойдем поближе» — ветка прерывания `1` («нет линии огня», врагов вне игнор-списка не осталось) у четырёх ходячих классов: `sub_5A00D0` (патруль), `sub_5A5B10` (штурм), `sub_5A9000`, `sub_5AB170` (их машины), одним и тем же телом {ДИЗ/ПСК: те же вызовы в том же порядке у всех четырёх}.
    /// 1. `sub_55C270(тело, 0, 0, 1)` — волна от тела ([`PassField::compute`]); занятые клетки волна не проходит, а пишет в таблицу упоров `dword_70FFD0` (у порта [`PassField::blocker`]).
    /// 2. Обход ВСЕГО набора видимых врагов `sub_5B4950` (цель, только что ушедшая в игнор, в нём тоже) по возрастанию номера (`std::set`): первый, в кого волна упёрлась (`sub_55CC20`: `rec[0] != -1`), даёт клетку `sub_55CAA0` — свободную клетку, ОТКУДА волна в него упёрлась (`+80/+84`). Маршрут к ней `sub_55C2E0` режется пополам `sub_530FD0` ([`ai_node::half_route`]).
    /// 3. Ни в кого не упёрлась — диск радиуса `6` вокруг САМОГО тела (`sub_5B47D0(клетка тела, 6)`), достигнутые клетки (`sub_5B54F0(..., 1)`), одна СЛУЧАЙНАЯ (`sub_5B54A0` → `sub_510C20(n)`), маршрут к ней целиком, без резки.
    ///
    /// Пустой маршрут — фаза `3`, ход сдан (у вызывающего — `false`). Прежде порт шёл к ближайшей к цели достижимой клетке и пускал подход только при «клетка цели достижима» — а клетку цели занимает сама цель, волна её не проходит, и подход не случался никогда (лог 2026-10-14: полиция china_town сдавала ход с 51 ОД, когда линию закрывал свой охранник).
    /// Порядок обхода — номера тел порта, а не номера сущностей движка {ВЫВ}: та же оговорка, что у [`Self::group_visible_hostiles`].
    #[must_use]
    pub(in crate::level::scene) fn ai_approach_plan(&self, body: usize) -> ApproachPlan {
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return ApproachPlan::Nowhere;
        };
        let Some(mover) = self.try_body(body) else {
            return ApproachPlan::Nowhere;
        };
        let Some(field) = self.mover_wave(body, mover.hex) else {
            return ApproachPlan::Nowhere;
        };
        let seen = self.ai_visible_hostiles(body).unwrap_or_default();
        match self.approach_goal(body, &field, seen) {
            ApproachGoal::Nowhere => ApproachPlan::Nowhere,
            ApproachGoal::Enemy(cell) => {
                let path = field.path_to(sealed, cell).unwrap_or_default();
                ApproachPlan::Enemy(ai_node::half_route(&path))
            }
            ApproachGoal::Disc(cells) => ApproachPlan::Disc(
                cells
                    .iter()
                    .map(|&cell| field.path_to(sealed, cell).unwrap_or_default())
                    .collect(),
            ),
        }
    }

    /// То же, что `ai_approach_plan(body).has_route()`, но по готовой волне и набору `seen` и без маршрутов к каждой клетке диска: для ответа «есть ли непустой маршрут» хватает первого достигнутого (в нём спуск по полю всегда непуст, пока расстояние > 0). Генератор случайных чисел не трогает.
    #[must_use]
    pub(in crate::level::scene) fn ai_approach_has_route(
        &self,
        body: usize,
        field: &PassField,
        seen: Vec<usize>,
    ) -> bool {
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return false;
        };
        match self.approach_goal(body, field, seen) {
            ApproachGoal::Nowhere => false,
            ApproachGoal::Enemy(cell) => {
                let path = field.path_to(sealed, cell).unwrap_or_default();
                !ai_node::half_route(&path).is_empty()
            }
            // `any` ленивый: строится маршрут только до первого непустого.
            ApproachGoal::Disc(cells) => cells.iter().any(|&cell| {
                field
                    .path_to(sealed, cell)
                    .is_some_and(|path| !path.is_empty())
            }),
        }
    }

    /// Выбор цели подхода (шаги 2–3 [`Self::ai_approach_plan`]) по готовой волне `field` и видимым врагам `seen` (порядок любой, внутри сортируется).
    fn approach_goal(&self, body: usize, field: &PassField, mut seen: Vec<usize>) -> ApproachGoal {
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return ApproachGoal::Nowhere;
        };
        let Some(mover) = self.try_body(body) else {
            return ApproachGoal::Nowhere;
        };
        seen.sort_unstable();
        let reached = seen.into_iter().find_map(|enemy| {
            u32::try_from(enemy)
                .ok()
                .and_then(|id| field.blocker(id))
                .map(|blocker| blocker.from)
        });
        if let Some(cell) = reached {
            return ApproachGoal::Enemy(cell);
        }
        let Some((x, y)) = sealed.coords(mover.hex) else {
            return ApproachGoal::Nowhere;
        };
        #[expect(
            clippy::cast_possible_wrap,
            reason = "grid coordinates are file-bounded (57x77 on the largest shipped map)"
        )]
        let disc = ai_node::candidate_disc(
            (x as i32, y as i32),
            APPROACH_DISC_RADIUS,
            sealed.width,
            sealed.height,
        );
        let cells: Vec<usize> = ai_node::keep_reachable(
            &disc,
            |(x, y)| {
                sealed
                    .index(x, y)
                    .is_some_and(|hex| field.distance(hex).is_some())
            },
            true,
        )
        .into_iter()
        .filter_map(|(x, y)| sealed.index(x, y))
        .collect();
        ApproachGoal::Disc(cells)
    }

    /// `|F|thinkAttack: выбираем лучшую точку и идем в нее` — откуда стрелять FIXED-телу (`sub_59CEB0`,
    /// блок `*(this+12) == 1`; см. [`crate::logic::ai_turn::AiWorld::reposition`]). Шаги:
    /// 1. `sub_5B47D0` — диск [`crate::logic::ai_node::POST_CANDIDATE_RADIUS`] вокруг ПОСТА (движок строит
    ///    список раз в `sub_59CAC0`, кэш на узле `+76`; порт — на каждый вызов);
    /// 2. `sub_55C270` — флуд ([`crate::logic::path::PassField`]); 3. `sub_5B54F0` — оставить достигнутые
    ///    (`+12 != -1`); 4. `sub_5B30F0` + `sub_5B48A0` — `FixedHexComparator` по точкам двух тел;
    /// 5. `sub_5B5370` — победитель = клетка тела: ходьбы нет (`None`).
    ///    ПОСТ ([`PopulationPlacement::spawn_hex`]) — чтение: узел `FixedEnemyNode` пишет `+44/+48` из клетки тела:
    /// ```asm
    /// 0x0059c898  mov  eax, [ebx + 0x18]   ; node+24 = the body's entity id
    /// 0x0059c8a4  call 0x5b5370            ; ...which cell it is standing on RIGHT NOW
    /// 0x0059c8ae  lea  esi, [ebx + 0x2c]   ; node+44 <- that cell
    /// 0x0059c8d1  push 0xa                 ; ...and the disc of radius 10 around it
    /// 0x0059c8d4  call 0x5b47d0
    /// ```
    /// `kind` выбирает предикат ([`crate::logic::ai_turn::AiSide::comparator_for`]). ХОДЯЩИЕ классы
    /// центрируют диск иначе (шаг 1 не общий; на этом `Patrol`/`WalkingTech` были неподключены):
    /// `fixed` (`sub_59CEB0`/`sub_59D950`) — ПОСТ, радиус `10`; `patrol`/`patroltech` (`sub_59FD00`, `sub_5A9000`) —
    /// клетка тела (`sub_5B5370`), радиус [`Self::ai_walk_radius`] = остаток МП. Радиус ≤ 0 — пустой
    /// список (`sub_59FD00` `0x59FE0D je 0x5A00A9`).
    #[must_use]
    pub(in crate::level::scene) fn ai_reposition_route(
        &self,
        body: usize,
        target: usize,
        kind: ai_node::HexComparatorKind,
    ) -> Option<Vec<usize>> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let mover = self.try_body(body)?;
        let victim = self.try_body(target)?;
        let walking = matches!(
            kind,
            ai_node::HexComparatorKind::Patrol | ai_node::HexComparatorKind::WalkingTech
        );
        let (centre, radius) = if walking {
            (mover.hex, self.ai_walk_radius_toward(body, Some(target)))
        } else {
            (mover.spawn_hex, ai_node::POST_CANDIDATE_RADIUS)
        };
        let (post_x, post_y) = sealed.coords(centre)?;
        #[expect(
            clippy::cast_possible_wrap,
            reason = "grid coordinates are file-bounded (57x77 on the largest shipped map)"
        )]
        let raw = ai_node::candidate_disc(
            (post_x as i32, post_y as i32),
            radius,
            sealed.width,
            sealed.height,
        );
        let field = self.mover_wave(body, mover.hex)?;
        let reachable = ai_node::keep_reachable(
            &raw,
            |(x, y)| {
                sealed
                    .index(x, y)
                    .is_some_and(|hex| field.distance(hex).is_some())
            },
            // Движок передаёт здесь `1`; что значит лишняя проверка `+52 == 0`, не прочитано — флаг несётся и ничего не делает (`keep_reachable`).
            true,
        );
        let candidates: Vec<usize> = reachable
            .into_iter()
            .filter_map(|(x, y)| sealed.index(x, y))
            .collect();

        let comparator = ai_node::HexComparator::new(
            [mover.position[0], mover.position[1]],
            [victim.position[0], victim.position[1]],
            Self::ai_weapon_range(mover, &self.level.item_tables),
        )
        .with_armament(
            Self::ai_assault_armament(mover, &self.level.item_tables, self.level.unit_inv.as_ref()),
            self.level.unit_inv.map_or(
                crate::logic::unit_inv::DAMAGE_FALL_OFF_FACTOR_DEFAULT,
                |inv| inv.damage_fall_off_factor,
            ),
        )
        .with_min_damage(mover.ai_min_damage);
        let point = |hex: usize| {
            let centre = sealed.hexes[hex].center;
            [centre[0], centre[1]]
        };
        let best = ai_node::pick_best(&candidates, |candidate, best| {
            comparator.prefers(kind, point(candidate), point(best))
        })?;
        if best == mover.hex {
            return None;
        }
        let path = field.path_to(sealed, best)?;
        if path.is_empty() {
            return None;
        }
        Some(path)
    }

    /// `v4`, который каждый `*HexComparator` считает в начале `operator()`, до общего `if (v4 > 1) --v4`. Две ветки движка (доказаны на [`crate::logic::ai_node::HexComparator::person_range`]):
    /// * ЧЕЛОВЕК суммирует колонку `range` оружия в руках и заряженного в него патрона, и даёт **ноль** без патрона: `je` движка пропускает сумму;
    /// * у МАШИНЫ ответ слота 7 безусловно перезаписывает (`sub_516690(sub_5B23E0(...))`), строка `tech.txt` уже представлена как оружие ([`crate::logic::people::TechInfo::as_weapon`]), `range` берётся прямо.
    #[must_use]
    pub(in crate::level::scene) fn ai_weapon_range(
        placement: &PopulationPlacement,
        tables: &ItemTables,
    ) -> i32 {
        let Some((weapon, ammo)) = Self::body_weapon(placement, tables) else {
            return 0;
        };
        if placement.is_vehicle {
            return weapon.range;
        }
        ai_node::HexComparator::person_range(weapon.range, ammo.map(|ammo| ammo.range))
    }

    /// Радиус без цели — для тестов ([`Self::ai_walk_radius_toward`] с `None`).
    #[must_use]
    #[cfg_attr(not(test), expect(dead_code, reason = "для тестов: радиус без цели"))]
    pub(in crate::level::scene) fn ai_walk_radius(&self, body: usize) -> i32 {
        self.ai_walk_radius_toward(body, None)
    }

    /// Радиус диска огневой клетки ХОДЯЩЕГО боевого класса: цепочка `sub_5B5280`/`sub_527720`/`sub_5B55B0`/
    /// `sub_5B56C0` из `sub_59FD00`, арифметика — [`crate::logic::ai_node::walk_candidate_radius`].
    /// Входы: МП тела (`sub_5B5280`) — [`PopulationPlacement::current_mp`]; полный оборот `sub_527720(2*pi)` —
    /// `angle_mp` + `turn_threshold_radians` (`8`); `dword_703EA4` — `mps_for_pose_change` (`7`); выстрел
    /// `sub_5B55B0` — [`shot::mp_cost`] (как `sub_537EF0` `0x537EF0`-`0x537F34`: `mp_to_shot` / `autoshot_mps_factor`
    /// для режима `2` БЕЗ гейта `qty_in_auto_shot > 1`); цена гекса `sub_516510` — `mp_per_hex` тела.
    /// Без `unit_inv.txt` резерва не вычислить — `0` («на этот ход клетку не выбирать»).
    ///
    /// С целью: голова лестницы `sub_527160(тело, позиция цели)` ([`Self::ai_damage_at`]) — урон доходит, ступени не покупаются и тело остаётся на месте (`{ДИЗ 0x59FDAC}`; у `sub_5A5730` тот же пролог). У техники этой проверки нет (`sub_5A9000` её не зовёт).
    #[must_use]
    pub(in crate::level::scene) fn ai_walk_radius_toward(
        &self,
        body: usize,
        target: Option<usize>,
    ) -> i32 {
        let Some(placement) = self.try_body(body) else {
            return 0;
        };
        let (Some(unit_inv), Some(movement)) = (self.level.unit_inv, placement.movement.as_ref())
        else {
            return 0;
        };
        let full_turn_mp =
            ai_node::angle_mp(std::f32::consts::TAU, unit_inv.turn_threshold_radians());
        // У классов ТЕХНИКИ пролог короче: `МП − выстрел(режим 0) − полный оборот`, без `mps_for_pose_change` (машина не меняет стойку) и без лестницы режимов. `{ДИЗ 0x5A9229}` (`patroltech`, `sub_5A9000`):
        // `call 0x5b5280` / `push 0; call 0x5b55b0; sub esi, eax` / `push 0x40c90fdb; call 0x527720; sub esi, eax` / `call 0x5b56c0`; побайтно то же в `assaulttech` (`0x5AB3A0`, `0x5ABD1F`). Человеческая ветка `sub_59FD00` вычитала бы лишние 7 ОД — три клетки шага дрона.
        if placement.is_vehicle {
            let shot_mp =
                Self::body_weapon(placement, &self.level.item_tables).map_or(0, |(weapon, _)| {
                    shot::mp_cost(
                        weapon,
                        accuracy::FireMode::Aimed,
                        &self.level.unit_inv_extra(),
                    )
                });
            return ai_node::mp_radius_hexes(
                placement.current_mp.unwrap_or(0) - shot_mp - full_turn_mp,
                movement.mp_per_hex,
            );
        }
        // `sub_5B55B0` на теле без пригодного в руках резервирует ноль.
        let shot_mp =
            Self::body_weapon(placement, &self.level.item_tables).map_or([0; 3], |(weapon, _)| {
                // Порядок лестницы: режим 0, затем 2, затем 1 (`0x59FD3E`/`0x59FD45`).
                [
                    shot::mp_cost(
                        weapon,
                        accuracy::FireMode::Aimed,
                        &self.level.unit_inv_extra(),
                    ),
                    shot::mp_cost(
                        weapon,
                        accuracy::FireMode::Autoshot,
                        &self.level.unit_inv_extra(),
                    ),
                    shot::mp_cost(
                        weapon,
                        accuracy::FireMode::Snapshot,
                        &self.level.unit_inv_extra(),
                    ),
                ]
            });
        ai_node::walk_candidate_radius(
            placement.current_mp.unwrap_or(0),
            full_turn_mp,
            unit_inv.mps_for_pose_change,
            shot_mp,
            movement.mp_per_hex,
            target.is_some_and(|target| self.ai_damage_at(body, target) != 0),
        )
        .radius
    }

    /// Что `AssaultHexComparator` находит в руках тела — [`crate::logic::ai_node::AssaultArmament`] (дизассемблер на каждом поле). Три источника, все порт уже читал:
    /// * огнестрел с патроном → сумма `basic_damage` обеих строк и `damage_falloff` ПАТРОНА (`sub_538050`/`sub_516A10(.., 5)` — собственный слот рук [`Self::body_weapon`]);
    /// * граната в руках → `strength / grenade_distance_factor` (`sub_527CC0`); [`PopulationPlacement::strength`] несёт только базовую колонку (`sub_516760` оригинала прибавляет живой модификатор, порт его не моделирует), бросок для тела с имплантами выходит чуть короче;
    /// * всё остальное, включая **каждую машину** → `None` и хвост `5.0`. Собственная ветка движка для машины разыменовывает нулевой `this` дважды и ловит access violation; не воспроизведено (ОТСТУПЛЕНИЕ).
    #[must_use]
    pub(in crate::level::scene) fn ai_assault_armament(
        placement: &PopulationPlacement,
        tables: &ItemTables,
        unit_inv: Option<&crate::logic::unit_inv::UnitInv>,
    ) -> ai_node::AssaultArmament {
        if placement.is_vehicle {
            return ai_node::AssaultArmament::None;
        }
        if let Some((weapon, Some(ammo))) = Self::body_weapon(placement, tables) {
            #[expect(
                clippy::cast_precision_loss,
                reason = "the column is an f32 in the original; this port parses it as an int"
            )]
            let falloff = ammo.damage_falloff as f32;
            return ai_node::AssaultArmament::Firearm {
                damage: weapon.basic_damage + ammo.basic_damage,
                falloff,
            };
        }
        // `sub_4FB390` тип `4`; группа рук та же, что сканирует `carried::armed_slot`.
        let held = placement
            .inventory
            .iter_group(crate::logic::death::Group::Hands)
            .find_map(|(_slot, item)| item.grenade(tables));
        match (held, placement.strength, unit_inv) {
            (Some(_), Some(strength), Some(inv)) if inv.grenade_distance_factor != 0.0 => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "the engine's own `cvtdq2ps` at 0x527CDE"
                )]
                let strength = strength as f32;
                ai_node::AssaultArmament::Grenade {
                    throw_distance: strength / inv.grenade_distance_factor,
                }
            }
            _ => ai_node::AssaultArmament::None,
        }
    }

    /// СЛЕДУЮЩАЯ точка патруля — `thinkPatrol` (`sub_5A13D0`, `0x5A13D0`): дошёл до точки — выбирает новую.
    /// РАВНОМЕРНО случайно: набор `sub_55C270` (`PassFieldCalcer`, слот 4 vtable; `sub_55C270` — и флуд) и `sub_5B54A0` =
    /// `vec[sub_510C20(len)]` без компаратора (`HexComparator` — у `thinkAttack`). Границу задаёт ЛИМИТ
    /// ГЕКСОВ ТЕЛА (`0x55D3B0`): `sub_55D3B0`/`sub_55D4C0` берут `budget = slot3()` (`sub_581A90`/`sub_581B00`,
    /// [`crate::logic::movepoints::hex_budget`], как контур игрока) и отдают волне `sub_55A080`, где это
    /// единственный предел. Не `MPLimitDrv` (`sub_5AD870`, MOVE ACTIVITY) и не `a4` (до волны — `a4 & 1`,
    /// ослабляет тест занятости `sub_55AC80`). ⚠️ Не объяснено: `loris` (`patrol`) в живом прогоне пересёк
    /// карту за три хода при том же бюджете. Не `PATROL_RADIUS` — это дальность ТРЕВОГИ (`sub_596A40`,
    /// `22.0`/`34.0`), `reachable(u32::MAX)` давал точку через всю карту. `None` — «мне некуда ходить!!!».
    #[must_use]
    #[cfg_attr(not(test), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn ai_patrol_draw(&mut self, body: usize) -> Option<usize> {
        self.patrol_draw_inner(body, false)
    }

    /// [`Self::ai_patrol_draw`], оставляющий поле волны для ходьбы к выбранной точке ([`World::patrol_field`]): `thinkPatrol` идёт к точке в том же проходе, и вторая заливка той же волны по тому же состоянию лишняя.
    #[must_use]
    pub(in crate::level::scene) fn ai_patrol_draw_keeping_field(
        &mut self,
        body: usize,
    ) -> Option<usize> {
        self.patrol_draw_inner(body, true)
    }

    fn patrol_draw_inner(&mut self, body: usize, keep_field: bool) -> Option<usize> {
        self.world.patrol_field = None;
        let budget = self.body_budget_hexes(body);
        if budget == 0 {
            return None;
        }
        let sealed = self.world.sealed_grid.as_ref()?;
        let mover = self.try_body(body)?;
        let start = mover.hex;
        // Целая волна идёт через кеш ([`WaveCache`]): та же, что `sense` залил этому телу в этом мире. В бою нужны только гексы в пределах лимита, и без готовой целой волны заливка дальше лимита не идёт. Выбранная точка лежит в пределах лимита, так что поле, оставленное ходьбе, ей хватает: спуск читает расстояния не дальше цели.
        let field = if budget == u32::MAX {
            self.mover_wave(body, start)?
        } else if let Some(whole) = self.cached_mover_wave(body, start) {
            whole
        } else {
            let occupancy = self.occupancy_for_mover(body);
            std::sync::Arc::new(self.walker_pass_field_bounded(
                body,
                sealed,
                start,
                Bound::Depth(budget),
                &occupancy,
            ))
        };
        let candidates: Vec<usize> = field
            .reachable(budget)
            .filter(|&hex| hex != start)
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let drawn = candidates[self.world.rng.next_below(candidates.len() as u32) as usize];
        if keep_field {
            self.world.patrol_field = Some(PatrolField { body, start, field });
        }
        Some(drawn)
    }

    /// Клетки зоны торгового бота — `sub_5B47D0(this + 32, 10, this + 40)`. `sub_598390` раскрывает её ОДИН раз при чтении узла, и бот не покидает результат до конца уровня; [`crate::logic::ai_node::candidate_disc`] — эта функция (уже портирована для диска поста `fixed`: полуоткрытый скан, настоящий `sqrt`), так что здесь вызов, а не вторая реализация.
    #[must_use]
    pub(in crate::level::scene) fn bot_zone_cells(&self, zone: ai_bot::BotZone) -> Vec<usize> {
        let Some(grid) = self.world.grid.as_ref() else {
            return Vec::new();
        };
        let Some((cx, cy)) = grid.coords(zone.home) else {
            return Vec::new();
        };
        let (Ok(cx), Ok(cy)) = (i32::try_from(cx), i32::try_from(cy)) else {
            return Vec::new();
        };
        ai_node::candidate_disc((cx, cy), zone.radius, grid.width, grid.height)
            .into_iter()
            .filter_map(|(x, y)| grid.index(x, y))
            .collect()
    }

    /// `sub_598AB0` — событие `5` наблюдателя `CivilianNode`: «кто-то ударил МЕНЯ». Единственное чувство гражданского во всём движке: `sub_59AD60` декодирует два события — `5` (это) и `6` (шум в `10.0`, заставляет заговорить и не меняет состояния); ни обработчика смерти, зрения или тревоги союзника в классе нет,
    /// пока пуля не попала в гражданского, он не знает о бое. Поднимается только для тел, что реально ведут `CivilianNode`: попадание в любое другое читать некому.
    /// ⚠️ Со стрелком зовёт ТОЛЬКО путь выстрела: гражданского, задетого гранатой или взрывом, не извещают — те пути не разрешают единственное тело «кто это сделал», как [`Self::fire_between`] (ОТСТУПЛЕНИЕ). Огонь на земле — [`Self::note_civilian_hit_without_attacker`].
    pub(in crate::level::scene) fn note_civilian_hit(&mut self, shooter: usize, victim: usize) {
        if !matches!(
            self.try_body(victim).map(|p| &p.behaviour),
            Some(ai_table::Behaviour::RandomNpc(_))
        ) {
            return;
        }
        let Some(faction) = self
            .try_body(shooter)
            .and_then(|placement| turn::side_of_team(&placement.team))
            .map(turn::Side::code)
        else {
            return;
        };
        let Some(away) = self.civilian_away_from(victim, shooter) else {
            return;
        };
        if let Some(placement) = self.try_body_mut(victim) {
            placement.civilian_hit = Some(Some(ai_node::CivilianAttacker {
                faction,
                away,
                // `sub_597BA0` в момент попадания — в порте всегда false (`AiWorld::civilian_weapon_nearby`).
                weapon_nearby: false,
            }));
        }
    }

    /// То же событие `5`, но от удара БЕЗ хозяина — огонь на земле. Оба ожога идут через `EntityDamagerImp` слот 2 (`sub_584A50`): {ДИЗ 0x5308FC `push 0xF`} (тело стоит в огне в начале хода, `sub_530710`) и {ДИЗ 0x5BF4E6 `push 0x2F`} (шаг по огню, `sub_5BF2B0`); слот пишет флаги в `[edi+0x2C]` и НОЛЬ атакующего в `[edi+0x30]` {ДИЗ 0x584A63, 0x584A66}.
    /// У обоих флагов взведён бит `8`, и человеческий слот урона `sub_584D60` рассылает событие {ДИЗ 0x584F32 `test byte [ebx+0x28],8` / 0x584F38 атакующий `[ebx+0x2C]` / 0x584F41 `call 0x52B9D0` / 0x584F4A `push 5`} с нулевым атакующим. `sub_598AB0` при `a2 == 0` всё равно ставит счётчик испуга и бег ({ПСК sub_598AB0}, [`ai_node::CivilianNode::on_hit`] с `None`).
    /// Уже припаркованный удар со стрелком не затирается: у движка `on_hit(None)` после `on_hit(стрелок)` не снимает ни фракцию, ни направление, а доставка у порта одна на ход.
    pub(in crate::level::scene) fn note_civilian_hit_without_attacker(&mut self, victim: usize) {
        let Some(placement) = self.try_body_mut(victim) else {
            return;
        };
        if !matches!(placement.behaviour, ai_table::Behaviour::RandomNpc(_)) {
            return;
        }
        if placement.civilian_hit.is_none() {
            placement.civilian_hit = Some(None);
        }
    }

    /// `CheckPoints` слот 3 для тела `randomNPC(<n>)` — точка, к которой оно идёт, разыгрываемая на месте, если её ещё нет. `wait` здесь всегда `false` (замер, [`crate::logic::checkpoints::CheckPoint`]): поэтому паузные состояния `5`/`2` `CivilianNode` — живой код, который поставочные данные `randomNPC` не запускают.
    pub(in crate::level::scene) fn civilian_point(
        &mut self,
        body: usize,
    ) -> Option<crate::logic::checkpoints::CheckPoint> {
        if let Some(point) = self
            .try_body(body)
            .and_then(|placement| placement.civilian_point)
        {
            return Some(point);
        }
        self.civilian_next_point(body);
        self.try_body(body)
            .and_then(|placement| placement.civilian_point)
    }

    /// `CheckPoints` слот 5 — `CircleCheckPoints::operator++` (`sub_523EF0`): свежий розыгрыш в квадрате `±spread` вокруг клетки, на которую тело было РАССТАВЛЕНО. Цикл движка проверяет лишь границы карты, разыгранная клетка может оказаться непроходимой — это ловит пустой маршрут ниже по течению, из-за чего состояние `3` перебрасывает до десяти раз за попытку.
    pub(in crate::level::scene) fn civilian_next_point(&mut self, body: usize) {
        let spread = match self.try_body(body).map(|placement| &placement.behaviour) {
            Some(ai_table::Behaviour::RandomNpc(spread)) => *spread,
            _ => return,
        };
        let Some(grid) = self.world.grid.as_ref() else {
            return;
        };
        let (width, height) = (grid.width, grid.height);
        let Some(base) = self
            .try_body(body)
            .and_then(|placement| grid.coords(placement.spawn_hex))
        else {
            return;
        };
        let drawn = crate::logic::checkpoints::CirclePoints::new(base, spread).draw(
            width,
            height,
            &mut self.world.rng,
        );
        let point = drawn.and_then(|drawn| {
            // Заимствуется заново, а не держится через розыгрыш: `self.world.rng` взят мутабельно выше.
            let cell = self
                .world
                .grid
                .as_ref()?
                .index(drawn.cell.0, drawn.cell.1)?;
            Some(drawn.as_check_point(cell))
        });
        if let Some(placement) = self.try_body_mut(body) {
            placement.civilian_point = point;
        }
    }

    /// Проекция `sub_5993A0`: собственная клетка тела в мировых XY плюс `range * direction`, возвращённая в клетку `sub_40E9F0`. `None` — три отказа движка вместе: вне карты, либо клетка с поднятым `+52` («занято», 56-байтная запись сетки).
    pub(in crate::level::scene) fn civilian_projected_cell(
        &self,
        body: usize,
        away: [f32; 3],
        range: i32,
    ) -> Option<usize> {
        let here = self.try_body(body)?.hex;
        let (x, y) = self.world.grid.as_ref()?.coords(here)?;
        let world = crate::logic::hex::hex_to_world(x, y, 0.0);
        #[expect(
            clippy::cast_precision_loss,
            reason = "the engine's own `cvtdq2ps` on the same int scalar"
        )]
        let range = range as f32;
        self.civilian_walkable(world[0] + range * away[0], world[1] + range * away[1])
    }

    /// Тот же тест для целого смещения `(dx, dy)` запасной ветки от текущей клетки — вторая половина `sub_5993A0`.
    pub(in crate::level::scene) fn civilian_offset_cell(
        &self,
        body: usize,
        dx: i32,
        dy: i32,
    ) -> Option<usize> {
        let here = self.try_body(body)?.hex;
        let grid = self.world.grid.as_ref()?;
        let (x, y) = grid.coords(here)?;
        let x = usize::try_from(i64::try_from(x).ok()? + i64::from(dx)).ok()?;
        let y = usize::try_from(i64::try_from(y).ok()? + i64::from(dy)).ok()?;
        let cell = grid.index(x, y)?;
        self.civilian_cell_is_free(cell).then_some(cell)
    }

    /// Мировая точка, возвращённая в индекс клетки, с теми же отказами, что у движка.
    pub(in crate::level::scene) fn civilian_walkable(&self, wx: f32, wy: f32) -> Option<usize> {
        let cell = self.world.sealed_grid.as_ref()?.world_to_hex(wx, wy)?;
        self.civilian_cell_is_free(cell).then_some(cell)
    }

    /// Отказ движка `*(cells + 56 * index + 52) != 0` в терминах порта: клетка, на которой уже кто-то стоит.
    pub(in crate::level::scene) fn civilian_cell_is_free(&self, cell: usize) -> bool {
        !self
            .bodies()
            .any(|(_, placement)| placement.hex == cell && !placement.is_gone())
    }

    /// Скан тел `sub_598550` — первое ЖИВОЕ тело, чей код фракции входит в маску обиды этого гражданского и в которое оно реально может стрелять отсюда. Тест движка — `sub_516670(entity) & *(node + 56)` и `sub_528330` («можно ли стрелять вообще»: оружие, патроны, цена ОД; линии огня нет, [`Self::ai_can_fire`]); этот шов — ответ порта и тот же, что у любого другого узла.
    pub(in crate::level::scene) fn civilian_hostile_in_sight(
        &self,
        body: usize,
        factions: u32,
    ) -> Option<usize> {
        if factions == 0 {
            return None;
        }
        self.bodies()
            .find(|&(index, placement)| {
                index != body
                    && !placement.is_gone()
                    && turn::side_of_team(&placement.team)
                        .is_some_and(|side| side.code() & factions != 0)
                    && self.ai_can_fire(body, index)
            })
            .map(|(number, _)| number)
    }

    /// Мировая точка по ИНДЕКСУ гекса — для двух дистанционных тестов входов штурмового узла (`ALERT_RADIUS`, [`NEAR_MISS_RADIUS`]). `z` = `0.0`: оба теста движка квадрируют три разности, но каждая клетка здесь — пол того же уровня, что тело, а высоты клетки у порта нет. Это упрощение, а не чтение.
    #[must_use]
    pub(in crate::level::scene) fn hex_world_point(&self, hex: usize) -> Option<[f32; 3]> {
        let (x, y) = self.world.grid.as_ref()?.coords(hex)?;
        Some(crate::logic::hex::hex_to_world(x, y, 0.0))
    }

    /// `sub_5A44A0` — «в меня стреляли», поднимается на каждом теле, к которому выстрел прошёл рядом. ДОКАЗАНО ДИЗАССЕМБЛЕРОМ (`0x5A44A0`, единственный писатель флага, прочитан целиком): тело запоминает клетку СТРЕЛКА, когда выстрел лёг в [`NEAR_MISS_RADIUS`] от него **или** тело было целью, и никогда — когда стрелок оно само.
    /// Не здесь — состояние-гейт (`2 <= state <= 4` отказывает в записи): [`PopulationPlacement::shot_at_from`], применяет [`crate::logic::ai_turn::AiSide`] — единственное место, видящее состояние узла. Флаг читает только штурмовой узел, поднимать его на каждом теле безвредно и избавляет от угадывания класса тела.
    pub(in crate::level::scene) fn note_shot_landed(
        &mut self,
        shooter: usize,
        impact: [f32; 3],
        target: Option<usize>,
    ) {
        let Some(shooter_hex) = self.body_hex(shooter) else {
            return;
        };
        let noticed: Vec<usize> = self
            .bodies()
            .filter(|(index, placement)| {
                *index != shooter
                    && !placement.is_gone()
                    && (target == Some(*index)
                        || distance3(placement.position, impact) < NEAR_MISS_RADIUS)
            })
            .map(|(index, _)| index)
            .collect();
        for index in noticed {
            self.body_mut(index).shot_at_from = Some(shooter_hex);
        }
    }

    /// Маршрут к уже выбранной точке патруля — `thinkPatrol`: «идем в заданную точку». `None` — случай пустого маршрута оригинала (`sub_55C2E0` ничего не вернул): тогда сохранённая точка кладётся туда, где стоит тело, а ход не кончается.
    #[must_use]
    #[cfg_attr(not(test), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn ai_patrol_path(
        &mut self,
        body: usize,
        target: usize,
    ) -> Option<Vec<usize>> {
        self.world.patrol_field = None;
        self.patrol_path_with(body, target, None)
    }

    /// [`Self::ai_patrol_path`] для ходьбы, идущей сразу за выбором точки: забирает поле, оставленное [`Self::ai_patrol_draw_keeping_field`], если оно считано для этого тела с этой клетки.
    #[must_use]
    pub(in crate::level::scene) fn ai_patrol_path_after_draw(
        &mut self,
        body: usize,
        target: usize,
    ) -> Option<Vec<usize>> {
        let kept = self.world.patrol_field.take().filter(|kept| {
            kept.body == body
                && self
                    .try_body(body)
                    .is_some_and(|mover| mover.hex == kept.start)
        });
        self.patrol_path_with(body, target, kept.map(|kept| kept.field))
    }

    fn patrol_path_with(
        &mut self,
        body: usize,
        target: usize,
        kept: Option<std::sync::Arc<PassField>>,
    ) -> Option<Vec<usize>> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let mover = self.try_body(body)?;
        if mover.hex == target {
            return None;
        }
        let field = match kept.or_else(|| self.cached_mover_wave(body, mover.hex)) {
            Some(field) => field,
            None => {
                let occupancy = self.occupancy_for_mover(body);
                // Спуск читает только расстояния до цели: дальше неё волна не нужна.
                std::sync::Arc::new(self.walker_pass_field_bounded(
                    body,
                    sealed,
                    mover.hex,
                    Bound::Target(target),
                    &occupancy,
                ))
            }
        };
        let path = field.path_to(sealed, target)?;
        if path.is_empty() {
            return None;
        }
        Some(path)
    }

    /// Лимит хода В ГЕКСАХ произвольного тела — [`Self::overlay_anchor_budget_hexes`] для тела по индексу, а не по якорю оверлея. Вне боя собственное короткое замыкание оригинала делает доступными все достижимые гексы (`sub_530530`), потому проверка боя первая.
    #[must_use]
    pub(in crate::level::scene) fn body_budget_hexes(&self, body: usize) -> u32 {
        if !self.world.combat.current {
            return u32::MAX;
        }
        let Some(placement) = self.try_body(body) else {
            return 0;
        };
        let Some(movement) = placement.movement.as_ref() else {
            // Тело вообще без снимка движения — машина (пока не пришла работа с tech).
            return 0;
        };
        movepoints::hex_budget(
            placement.current_mp.unwrap_or(0),
            movement.mp_per_hex,
            movement.overloaded,
        )
    }

    /// Зеркало: достижимый гекс, который уводит `body` от `from` ДАЛЬШЕ всего — что делает паникующее тело (`sub_5B8C20`: бегство строит список кандидатов и ставит движение).
    #[must_use]
    pub(in crate::level::scene) fn ai_route_away_from(
        &self,
        body: usize,
        from: usize,
    ) -> Option<(usize, Vec<usize>)> {
        self.ai_route(body, from, false)
    }

    /// Общее тело двух: оценить каждый достижимый гекс по дистанции до `other` и взять крайний; `toward` решает, какой конец.
    #[must_use]
    pub(in crate::level::scene) fn ai_route(
        &self,
        body: usize,
        other: usize,
        toward: bool,
    ) -> Option<(usize, Vec<usize>)> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let mover = self.try_body(body)?;
        let anchor = Vec3::from_array(self.try_body(other)?.position);
        let field = self.mover_wave(body, mover.hex)?;
        let distance =
            |hex: usize| Vec3::from_array(sealed.hexes[hex].center).distance_squared(anchor);
        // Все гексы, которых поле вообще достигает. Лимит ОД применяет `MovingBody::start` позже, как для клика игрока: маршрут может быть длиннее очков хода и проходится, сколько хватит.
        let candidates = field.reachable(u32::MAX).filter(|&hex| hex != mover.hex);
        let best = if toward {
            candidates.min_by(|&a, &b| {
                distance(a)
                    .partial_cmp(&distance(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        } else {
            candidates.max_by(|&a, &b| {
                distance(a)
                    .partial_cmp(&distance(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        }?;
        // Стоять на месте — не ход: если ничто достижимое не лучше текущего места, маршрута в смысле узла нет.
        let here = distance(mover.hex);
        let improved = if toward {
            distance(best) < here
        } else {
            distance(best) > here
        };
        if !improved {
            return None;
        }
        let path = field.path_to(sealed, best)?;
        if path.is_empty() {
            return None;
        }
        Some((best, path))
    }
}
