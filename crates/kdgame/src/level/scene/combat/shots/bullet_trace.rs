//! Трасса первой пули: смещение, отказ линии огня, тела на пути, попадание в жертву, разброс промаха.

use super::*;

/// Почему пуля не вылетела ([`GameScene::trace_first_bullet`]).
pub(super) enum Untraced {
    /// Первая пуля очереди не нашла линии стрельбы ни к одной кости цели (стена; у стрелка не из отряда — ещё и не-враждебное тело): отказ с репликой и строкой ([`GameScene::refuse_line_of_fire`]).
    NoLineOfFire,
    /// Нет таблицы, тела или оружия, отказ резолвера: пуля просто не идёт.
    NotFired,
}

/// Исход трассы одной пули: бросок, линия огня и дуло с прицелом, по которым она шла.
pub(super) struct TracedBullet {
    pub(super) bullet: attack::BulletResolved,
    pub(super) line: shot::LineOfFire,
    pub(super) muzzle: Vec3,
    pub(super) aim: Vec3,
}

/// ≙ `sub_5BDF90` — подбор отклонения пули очереди под УЖЕ решённый ПРОМАХ: оригинал ищет
/// кандидата, который в цель не бьёт; задеть можно только ВРАЖДЕБНОГО и только если стреляет не
/// игрок. Алгоритм:
/// 1. конус = `tan(max_scatter°·π/180)`, по умолчанию `10°` (`v79 = 10.0`, `WeaponInfo+0x98`); 2.
///    случайный перпендикуляр прицела `(y²+z², −x·y, −x·z)` (на осевом направлении вырождается в
///    ноль, как у оригинала), повёрнутый на `φ ∈ [0, 2π)` формулой Родрига (ОТСТУПЛЕНИЕ:
///    `sub_4B0950`/`sub_4B07C0` не вскрыты); 3. `full = перпендикуляр · конус · |прицел|`; 4.
///    восемь долей `{0..7}·0.125` от `full` в порядке Fisher-Yates (`j = rand % (i+1)`; движок —
///    `libc rand()`, порт — `Lehmer::next_below`);
/// 5. кандидат `k`: `normalize(прицел + full·frac_k)`, широкий луч по телам (`sub_51FFD0`, без
///    стрелка). ГОДЕН: пустой луч ИЛИ задет ВРАЖДЕБНЫЙ (`sub_5767A0` ≙ `hostile_between_in`); НЕ
///    ГОДЕН: бьёт в цель, задет кто-то при стрелке отряда (`{ДИЗ 0x5BE402 cmp eax,4}`) или
///    невраждебный; 6. хвосты: промах без кандидата — исходная дельта (у порта `None`), попадание
///    без кандидата — отклонение 0. Свободная функция ради заимствований `fire_one_bullet`
///    (`&entities`, `&mut rng`, `&alignment`); возвращает `(задетый, дистанция до цилиндра)` — пуля
///    попадает в него БЕЗ броска точности ([`attack::resolve_certain_hit`]).
#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub(in crate::level::scene) fn scatter_first_miss_in(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &[BodyCandidate],
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> Option<(usize, f32)> {
    scatter_miss_in(
        entities,
        rng,
        alignment,
        candidates,
        shooter_index,
        target_index,
        muzzle,
        aim,
        cone_deg,
    )
    .victim
}

/// Осевой ящик треугольников; `None` — треугольников нет.
pub(super) fn mesh_bounds(mesh: &[[Vec3; 3]]) -> Option<([f32; 3], [f32; 3])> {
    let mut points = mesh.iter().flatten();
    let first = *points.next()?;
    let (low, high) = points.fold((first, first), |(low, high), &point| {
        (low.min(point), high.max(point))
    });
    Some((low.to_array(), high.to_array()))
}

/// Длина широкого луча кандидата отклонения: {ДИЗ 0x51FFD0} `v30 = 1.0e10` — начальное «ближайшее», луч до бесконечности.
pub(super) const CANDIDATE_RAY_REACH: f32 = crate::core::consts::FLOAT_CEILING;

/// Итог `sub_5BDF90` для промаха: кого задел принятый кандидат и КУДА он отклонил направление.
pub(in crate::level::scene) struct MissScatter {
    /// Задетый враждебный и дистанция до его объёма; `None` — луч ушёл мимо всех. Исход пули решает не он, а трасса выбранного направления ([`GameScene::bullet_trace_end`]).
    #[cfg_attr(not(test), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) victim: Option<(usize, f32)>,
    /// Прибавка к дельте прицела (`rec` результата `sub_5BDF90` = дельта + эта прибавка): `full * frac_k` принятого кандидата, а если не принят ни один из восьми — `full * rand` (`v84 = sub_510BE0()`, ветка `LABEL_34`).
    /// `None` — направление не определено: прицел строго вдоль оси X (или нулевой). Перпендикуляр оригинала `cross(d, eₓ)` там нулевой, нормировка `1/sqrt(0)` даёт NaN ({ДИЗ 0x5BE1A5..0x5BE247}), и луч с NaN ничего не задевает {ВЫВ}: промах остаётся промахом без трассы.
    pub(in crate::level::scene) offset: Option<Vec3>,
}

/// Полный разбор `sub_5BDF90` для промаха: [`scatter_first_miss_in`] плюс само отклонение направления, по которому `sub_5BDCA0` гонит луч (`sub_5BDE90`).
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn scatter_miss_lazy(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &mut dyn FnMut(Vec3, Vec3) -> Vec<BodyCandidate>,
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> MissScatter {
    scatter_lazy(
        entities,
        rng,
        alignment,
        candidates,
        shooter_index,
        target_index,
        muzzle,
        aim,
        cone_deg,
        false,
    )
}

/// `sub_5BDF90` для УДАЧНОГО броска: прибавка к дельте прицела — `full·k/8` первого в перемешанном порядке кандидата, чей широкий луч (`sub_51FFD0`) ближайшим задел саму цель ({ДИЗ 0x5BE3E4}: `cmp esi, eax` с номером цели); ни одного — ноль, пуля идёт точно в прицел ({ДИЗ 0x5BE462..0x5BE478}: при `var_25 != 0` и непринятом кандидате (`bl == 0`) отклонение обнуляется). На вырожденном направлении (прицел вдоль оси X) лучи кандидатов — NaN и никого не задевают {ВЫВ}: тоже ноль.
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn scatter_hit_lazy(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &mut dyn FnMut(Vec3, Vec3) -> Vec<BodyCandidate>,
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> Vec3 {
    scatter_lazy(
        entities,
        rng,
        alignment,
        candidates,
        shooter_index,
        target_index,
        muzzle,
        aim,
        cone_deg,
        true,
    )
    .offset
    .unwrap_or(Vec3::ZERO)
}

/// Срезовые входы для тестов: тот же перебор, кандидаты — готовый список на каждый луч.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn scatter_miss_in(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &[BodyCandidate],
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> MissScatter {
    scatter_miss_lazy(
        entities,
        rng,
        alignment,
        &mut |_, _| candidates.to_vec(),
        shooter_index,
        target_index,
        muzzle,
        aim,
        cone_deg,
    )
}

/// См. [`scatter_miss_in`].
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn scatter_hit_in(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &[BodyCandidate],
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> Vec3 {
    scatter_hit_lazy(
        entities,
        rng,
        alignment,
        &mut |_, _| candidates.to_vec(),
        shooter_index,
        target_index,
        muzzle,
        aim,
        cone_deg,
    )
}

/// Общий перебор кандидатов `sub_5BDF90`; `hit` — исход броска (`var_25`), меняет только правило приёма кандидата и запасной вариант. `candidates(начало, конец)` отдаёт тела для одного широкого луча: все, кого он может задеть, в порядке реестра.
#[allow(clippy::too_many_arguments)]
pub(super) fn scatter_lazy(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    candidates: &mut dyn FnMut(Vec3, Vec3) -> Vec<BodyCandidate>,
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
    hit: bool,
) -> MissScatter {
    let none = MissScatter {
        victim: None,
        offset: hit.then_some(Vec3::ZERO),
    };
    let delta = aim - muzzle;
    let len = delta.length();
    if len <= f32::EPSILON {
        return none;
    }
    let dir = delta / len;
    // Перевёрнутый порядок компонент — как в декомпиле (v63[0]=v35, v63[1]=v34, v63[2]=v36); на строго осевом направлении вырождается в ноль, как у оригинала.
    let perp0 = Vec3::new(
        dir.y * dir.y + dir.z * dir.z,
        -(dir.x * dir.y),
        -(dir.x * dir.z),
    );
    let perp_len = perp0.length();
    if perp_len <= f32::EPSILON {
        return none;
    }
    let perp = perp0 / perp_len;
    let phi = rng.next_f32() * std::f32::consts::TAU;
    // Родриг: dir·perp = 0, третья компонента выпадает.
    let perp_rot = perp * phi.cos() + dir.cross(perp) * phi.sin();
    let full = perp_rot * (cone_deg.to_radians().tan() * len);
    // `{0..7}` в Fisher-Yates-порядке вперёд: j = rand % (i+1).
    let mut order: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
    for i in 1..8 {
        let j = rng.next_below(u32::try_from(i).unwrap() + 1) as usize;
        order.swap(i, j);
    }
    // {ДИЗ sub_5BDF90} `v84 = sub_510BE0()`: запасное отклонение `full * rand`, если ни один из восьми кандидатов не принят (`LABEL_34`).
    let fallback = full * rng.next_f32();
    let side_is_player = entities
        .entry(shooter_index)
        .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
    // Кандидаты луча (`candidates`) — все тела кроме стрелка (цель НЕ исключена: кандидат, бьющий в цель, промаху не годен — отдельный гейт ниже), треугольниками своей позы ([`GameScene::bullet_bodies`]).
    for frac_index in order {
        let frac = frac_index as f32 * 0.125;
        let cand = delta + full * frac;
        let clen = cand.length();
        if clen <= f32::EPSILON {
            continue;
        }
        let dir_k = cand / clen;
        // {ДИЗ 0x51FFD0} луч без конца: ближайшее тело ищется от `1.0e10`, а не до точки прицела — тело ЗА целью тоже задевается.
        let end = muzzle + dir_k * CANDIDATE_RAY_REACH;
        // Тела, которых этот луч не может задеть (ящик позы мимо), даже не собираются: исход и порядок ничьих те же ([`GameScene::bullet_bodies_on_ray`]).
        let on_ray = candidates(muzzle, end);
        match shot::line_of_fire(muzzle, end, None, &on_ray) {
            shot::LineOfFire::BlockedByBody { id, .. } if hit => {
                if id as usize == target_index {
                    return MissScatter {
                        victim: None,
                        offset: Some(full * frac),
                    };
                }
                continue;
            }
            // Удачному броску пустой луч не годен: ищется кандидат, бьющий в цель.
            _ if hit => continue,
            shot::LineOfFire::BlockedByBody { id, distance, .. } => {
                let hit = id as usize;
                if hit == target_index {
                    continue;
                }
                if side_is_player {
                    continue;
                }
                if !hostile_between_in(entities, alignment, shooter_index, hit) {
                    continue;
                }
                return MissScatter {
                    victim: Some((hit, distance)),
                    offset: Some(full * frac),
                };
            }
            // Пустой луч — годен: пуля уходит мимо всех, но по ОТКЛОНЁННОМУ направлению.
            _ => {
                return MissScatter {
                    victim: None,
                    offset: Some(full * frac),
                };
            }
        }
    }
    MissScatter {
        victim: None,
        offset: Some(if hit { Vec3::ZERO } else { fallback }),
    }
}

impl GameScene {
    /// Бросок жребия точности и трасса одной пули: стрелок, цель, броня, блокеры, `attack::resolve_pull`
    /// со счётом один. `Err` — пуля не вылетела: [`Untraced::NoLineOfFire`] — первая пуля очереди не нашла линии ни к одной кости цели (стена), [`Untraced::NotFired`] — нет таблицы, тел, отказ резолвера (текст в журнале).
    pub(super) fn trace_first_bullet(
        &mut self,
        shot: &ActiveShot,
        shooter_index: usize,
        target_index: usize,
    ) -> Result<TracedBullet, Untraced> {
        let Some(inv) = self.level.unit_inv else {
            return Err(Untraced::NotFired);
        };
        // Заимствование по частям, как у брата-выстрела выше.
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.world.entities, shooter_index),
            Self::body_of(&self.world.entities, target_index),
        ) else {
            return Err(Untraced::NotFired);
        };
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.level.item_tables) else {
            return Err(Untraced::NotFired);
        };
        let Some(health) = target_body.health else {
            return Err(Untraced::NotFired);
        };
        // Дуло и прицел — ТОЧКИ ПУЛИ, а не глаз: [`Self::bullet_muzzle`], [`Self::aim_candidates`]. Линию спрашивает КАЖДАЯ пуля очереди: `sub_5BA800` строит запись заново (`sub_5B9AA0` обнуляет `rec[14]`), так что `++rec[14] == 1` в `sub_5BA230` верно всегда. Перебор костей цели, первая с чистой линией геометрии (`sub_5B9540` → `sub_521180`) — прицел; ни одной — отказ и остановка очереди (`mgr+76`).
        let muzzle = self.fire_bullet_muzzle(shooter_index, weapon.barrel);
        let candidates = self.aim_candidates(target_index);
        let fire_trace = FireTrace::for_shot(&self.level, &self.objects, self.world.clock_seconds);
        // `sub_5B9540` на кость спрашивает И геометрию (шаг 1), И тела (шаг 2) — правилом [`Self::line_bodies_for_shot`]: стрелку отряда тела не мешают вовсе, прочему мешают только не-враждебные. Отказ по любому из шагов — «нет линии огня» без трат.
        let gate = self.line_bodies_for_shot(shooter_index, &[target_index]);
        let clear_aim = candidates.iter().copied().find(|&candidate| {
            shot::line_of_fire(muzzle, candidate, Some(&fire_trace), &gate).is_clear()
        });
        let Some(aim) = clear_aim else {
            return Err(Untraced::NoLineOfFire);
        };
        let shooter = attack::Shooter {
            muzzle,
            weapon,
            ammo,
            unit_accuracy: shooter_body.effective_accuracy(),
            fixed_accuracy: shooter_body.vehicle_shot_accuracy(),
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: shot.mp_at_pull,
        };
        // Та же подстановка `base`-строки для голой цели, что в [`Self::fire_at_cursor`] (`{ДИЗ 0x58475A..0x58476F}`, {ДАН} `armors.txt base`).
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.level.item_tables));
        let bare_armor;
        let armor = match worn_armor {
            Some(armor) => armor,
            None => {
                bare_armor = damage::bare_body_armor();
                &bare_armor
            }
        };
        let from_rear = Self::shot_from_rear(target_body.facing_degrees, muzzle, aim);
        let target = attack::Target {
            aim,
            armor: Some(armor),
            from_rear,
            resistances: target_body.resistances,
            health,
            vehicle: target_body.is_vehicle,
        };
        let pull = match attack::resolve_pull(
            &inv,
            &shooter,
            &target,
            shot.fire_mode,
            1,
            // Полёт пули СОЗДАННОГО выстрела (состояние 13 ≙ `sub_5BA230`) гейта ОЗ не имеет: цену спрашивает фабрика (`sub_528330`), активность летит без повторного вопроса — иначе принятый фабрикой выстрел сгорал бы тут.
            false,
            Some(&FireTrace::for_shot(
                &self.level,
                &self.objects,
                self.world.clock_seconds,
            )),
            // Те же тела, что у шага 2 выше: кого пуля ПОЙМАЕТ по пути, решает трасса пули ([`Self::bullet_trace_end`]), а не отказ.
            &gate,
            &mut self.world.rng,
        ) {
            Err(attack::ShotRejected::Blocked(_)) => return Err(Untraced::NoLineOfFire),
            Err(rejected) => {
                eprintln!(
                    "kdrport level {}: bullet {shooter_index} -> {target_index} not fired: \
                     {rejected:?}",
                    self.level.name
                );
                // Телеметрия headless-прогона: пуля СОЗДАННОГО выстрела не вылетела.
                self.note_trace(
                    "bullet_not_fired",
                    Some(shooter_index),
                    Some(target_index),
                    format!("{rejected:?}"),
                );
                return Err(Untraced::NotFired);
            }
            Ok(pull) => pull,
        };
        let Some(bullet) = pull.bullets.first().copied() else {
            return Err(Untraced::NotFired);
        };
        Ok(TracedBullet {
            bullet,
            line: pull.line,
            muzzle,
            aim,
        })
    }

    /// Запомнить отказ линии огня по паре ([`CombatInFlight::line_refusals`]); `false` — одного из тел нет.
    pub(super) fn remember_line_refusal(&mut self, shooter: usize, target: usize) -> bool {
        let (Some(shooter_at), Some(target_at)) = (
            self.try_body(shooter).map(|body| body.position),
            self.try_body(target).map(|body| body.position),
        ) else {
            return false;
        };
        self.inflight
            .line_refusals
            .retain(|known| !(known.shooter == shooter && known.target == target));
        self.inflight.line_refusals.push(LineRefusal {
            shooter,
            target,
            shooter_at,
            target_at,
        });
        true
    }

    /// Отказ линии стрельбы на ЛЮБОЙ пуле очереди: `sub_5BA230` ставит `mgr+76`, `sub_5BA040` обнуляет остаток очереди и активность уходит домой без отдачи ([`shoot_activity::ShootActivity::interrupt`]); `sub_5BA800` вернул `0` до `AmmoDec` — патрон отказанной пули цел, уже вылетевшие остаются.
    /// ОД оригинал платит на хвосте активности и только если вылетела хоть одна пуля (`UpdateMPDrv`, бит `4` в `sub_5BBE30`): списанные на спуске ([`ActiveShot::mp_paid`]) возвращаются, лишь когда не вылетело ничего.
    /// Стороне игрока (`sub_516670 == 4`, `{ДИЗ sub_5BDCA0}`) `sub_5B9760` шлёт событие `19` (реплика `no line of fire`, свой гейт — `human_sound_strategy`) и строку `str_res["no_lof"]` с именем стрелка (`sub_52B5B0`) в ленту (`sub_56E350`); прочим — тишина.
    /// ИИ запоминает отказ ([`CombatInFlight::line_refusals`]): ветка узла «нет линии огня» ([`Self::ai_can_fire`]).
    pub(super) fn refuse_line_of_fire(
        &mut self,
        shot: &mut ActiveShot,
        shooter: usize,
        target: usize,
    ) {
        shot.activity.interrupt();
        let refund = if shot.activity.has_fired() {
            0
        } else {
            core::mem::take(&mut shot.mp_paid)
        };
        if refund != 0 {
            if let Some(body) = self.try_body_mut(shooter) {
                body.current_mp = body.current_mp.map(|mp| mp + refund);
            }
        }
        if !self.remember_line_refusal(shooter, target) {
            return;
        }
        eprintln!(
            "kdrport level {}: shot {shooter} -> {target} refused: no line of fire (level geometry, \
             or a non-hostile body for an AI shooter, before every shot bone) -- no round, \
             no move points spent",
            self.level.name
        );
        // Телеметрия headless-прогона: отказ по линии огня.
        self.note_trace("shot_no_line", Some(shooter), Some(target), String::new());
        let player_side = self
            .try_body(shooter)
            .is_some_and(|body| turn::side_of_team(&body.team) == Some(turn::Side::Player));
        if !player_side {
            return;
        }
        self.dispatch_entity_event(shooter, EntityEvent::from_raw(19), EventArg::None);
        let name = self
            .try_body(shooter)
            .map(|body| body.display_name.clone())
            .unwrap_or_default();
        self.post_message(str_res::format1(self.level.strings.get("no_lof"), &name));
    }

    /// Каждая пуля подбирает своё отклонение направления (`sub_5BDF90`); кого она ранит, решает трасса этого направления ([`Self::fire_one_bullet`], {ДИЗ 0x5BDCA0} → `sub_5BDE90`).
    /// {ПСК sub_5BA800} запись, которой `sub_5BA230` ведёт счёт (`rec[14]`), каждый раз новая (`sub_5B9AA0` обнуляет поле), так что КАЖДАЯ пуля идёт по `sub_5BDCA0` → `sub_5BDF90`; нулевой вектор `0x711244` (никем не пишется) уходит лишь в неиспользуемую ветку.
    /// Удачный бросок — кандидат, бьющий в цель ([`scatter_hit_in`]), неудачный — мимо неё ([`scatter_miss_in`]). `None` — направление промаха не определено (прицел вдоль оси X): пуля без трассы остаётся промахом.
    pub(super) fn pick_bullet_offset(
        &mut self,
        shot: &mut ActiveShot,
        shooter_index: usize,
        target_index: usize,
        muzzle: Vec3,
        aim: Vec3,
        hit: bool,
    ) -> Option<Vec3> {
        // Счёт пуль очереди справочный: ни запрос линии, ни подбор отклонения от номера пули не зависят.
        shot.activity.manager.take_bullet_ordinal();
        let cone_deg = Self::body_of(&self.world.entities, shooter_index)
            .and_then(|body| Self::body_weapon(body, &self.level.item_tables))
            .map_or(10.0, |(weapon, _)| attack::cone_angle_degrees(weapon));
        if !hit {
            // Приёмочный шов: сам факт подбора направления промаха.
            self.inflight.scatter_picks += 1;
        }
        // Тела для каждого луча собирает замыкание, читающее сцену целиком, поэтому генератор берётся копией (`Lehmer` — `Copy`) и возвращается на место сразу после перебора: из замыкания он недоступен и не нужен.
        let mut rng = self.world.rng;
        let scene = &*self;
        let mut candidates =
            |origin: Vec3, end: Vec3| scene.bullet_bodies_on_ray(&[shooter_index], origin, end);
        let offset = if hit {
            Some(scatter_hit_lazy(
                &scene.world.entities,
                &mut rng,
                &scene.world.alignment,
                &mut candidates,
                shooter_index,
                target_index,
                muzzle,
                aim,
                cone_deg,
            ))
        } else {
            scatter_miss_lazy(
                &scene.world.entities,
                &mut rng,
                &scene.world.alignment,
                &mut candidates,
                shooter_index,
                target_index,
                muzzle,
                aim,
                cone_deg,
            )
            .offset
        };
        self.world.rng = rng;
        offset
    }

    /// Объёмы тел карты для трассы пули, кроме `exclude`: каждое тело на карте ([`Self::bodies_on_map`]) треугольниками своей текущей позы, если она известна ([`Self::bullet_body`]), иначе стоячим цилиндром.
    /// {ДИЗ 0x51FFD0} широкий луч подбора отклонения обходит реестр сущностей и для каждой зовёт трассу её меша (`sub_547DA0` → слот `+0x2C` = `RealEntity::trace`, {ДИЗ 0x44A9C0}); трасса пули `sub_5208F0` (маска `0x80`, бит `8` снят — путь меша, а не `trace+as_box`) — тот же меш.
    /// Все тела без отсева по лучу: для тестов; игра берёт [`Self::bullet_bodies_on_ray`].
    #[cfg(test)]
    pub(in crate::level::scene) fn bullet_bodies(&self, exclude: &[usize]) -> Vec<BodyCandidate> {
        self.bodies_on_map()
            .filter(|&(index, _)| !exclude.contains(&index))
            .map(|(index, placement)| self.bullet_body(index, placement.position))
            .collect()
    }

    /// [`Self::bullet_bodies`] для ОДНОГО отрезка `origin -> end` (так же, как его читает [`shot::line_of_fire`]: направление — нормированная разность концов): тело, чей ящик позы луч не пересекает, в список не попадает. {ДИЗ 0x44AA27} это тот же первый отсев `RealEntity::trace` (мировой ящик сущности до перебора треугольников), а [`pick::body_ray_distance`] делает его же внутри, так что дальность до такого тела всё равно `None`: исход тот же, но треугольники далёких тел не собираются. Порядок оставшихся прежний (ничьи решает он). Тело без позы (цилиндр) остаётся, шов теста ([`GameScene::posed_mesh_seam`]) идёт как есть. Отсев — по грубому ящику ([`GpuLevel::character_loose_aabb`]), он содержит точный.
    /// Для вырожденного отрезка список пуст: `line_of_fire` на нём тела не смотрит.
    pub(in crate::level::scene) fn bullet_bodies_on_ray(
        &self,
        exclude: &[usize],
        origin: Vec3,
        end: Vec3,
    ) -> Vec<BodyCandidate> {
        // Те же две строки, что в начале `line_of_fire`: вырожденный отрезок кандидатов не спрашивает.
        let offset = end - origin;
        let distance = offset.length();
        if distance <= f32::EPSILON {
            return Vec::new();
        }
        let direction = offset / distance;
        self.bodies_on_map()
            .filter(|&(index, _)| !exclude.contains(&index))
            .filter(|&(index, _)| {
                if self.inflight.posed_mesh_seam.contains_key(&index) {
                    return true;
                }
                self.bullet_loose_box(index).map_or(true, |(low, high)| {
                    pick::ray_vs_aabb(origin, direction, low, high).is_some()
                })
            })
            .map(|(index, placement)| self.bullet_body(index, placement.position))
            .collect()
    }

    /// Грубый ящик нарисованной позы тела для отсева лучей ([`GpuLevel::character_loose_aabb`]); `None` — позы нет (не нарисовано, безоконный прогон).
    pub(in crate::level::scene) fn bullet_loose_box(
        &self,
        body: usize,
    ) -> Option<([f32; 3], [f32; 3])> {
        let drawn = self.drawn_body(body)?;
        self.world.gpu.as_ref()?.character_loose_aabb(drawn)
    }

    /// Кандидат-тело трассы пули: треугольники позы и их ящик (отсев, как мировой ящик `this+0x214` у `RealEntity::trace`), а без позы — цилиндр.
    pub(in crate::level::scene) fn bullet_body(
        &self,
        index: usize,
        base: [f32; 3],
    ) -> BodyCandidate {
        if let Some(seam) = self.inflight.posed_mesh_seam.get(&index) {
            return BodyCandidate {
                id: index as u32,
                base,
                lying: false,
                posed: mesh_bounds(seam),
                mesh: Some(seam.clone()),
            };
        }
        // Поза этого кадра собирается один раз на все вопросы кадра (кэш прохода тел), здесь — только счётчик ссылок.
        let posed = self.bullet_posed_world(index);
        BodyCandidate {
            id: index as u32,
            base,
            lying: false,
            posed: posed.map(|posed| (posed.low, posed.high)),
            mesh: posed.map(|posed| posed.triangles.clone()),
        }
    }

    /// Поза нарисованного тела этого кадра (треугольники и их ящик); `None` — тело не нарисовано или нет GPU-стороны (безоконный прогон).
    fn bullet_posed_world(&self, body: usize) -> Option<&crate::level::skin_pass::PosedWorld> {
        let drawn = self.drawn_body(body)?;
        self.world.gpu.as_ref()?.character_world_posed(drawn)
    }

    /// Ящик текущей позы тела в мире (габарит треугольников [`Self::bullet_body`]); `None` — позы нет. Треугольники не копируются.
    pub(in crate::level::scene) fn bullet_posed_box(
        &self,
        body: usize,
    ) -> Option<([f32; 3], [f32; 3])> {
        if let Some(seam) = self.inflight.posed_mesh_seam.get(&body) {
            return mesh_bounds(seam);
        }
        let posed = self.bullet_posed_world(body)?;
        Some((posed.low, posed.high))
    }

    /// Пуля, которую трасса привела в тело `victim` (не в цель): попадание без броска точности по ЗАДЕТОМУ — его броня, тыл, сопротивления, пул ([`attack::resolve_certain_hit`]).
    /// `(пуля, None)` — у задетого нет пула или у стрелка оружия: пуля остаётся как есть.
    pub(super) fn bullet_into_victim(
        &mut self,
        shot: &ActiveShot,
        shooter_index: usize,
        muzzle: Vec3,
        victim: usize,
        distance: f32,
        bullet: attack::BulletResolved,
    ) -> (attack::BulletResolved, Option<usize>) {
        let Some(shooter) = Self::body_of(&self.world.entities, shooter_index).and_then(|body| {
            Self::body_weapon(body, &self.level.item_tables).map(|(weapon, ammo)| attack::Shooter {
                muzzle,
                weapon,
                ammo,
                unit_accuracy: body.effective_accuracy(),
                fixed_accuracy: body.vehicle_shot_accuracy(),
                sitting: body.stance == movepoints::Stance::Crouch,
                current_mp: shot.mp_at_pull,
            })
        }) else {
            return (bullet, None);
        };
        let Some(victim_body) = Self::body_of(&self.world.entities, victim) else {
            return (bullet, None);
        };
        let Some(victim_health) = victim_body.health else {
            return (bullet, None);
        };
        let worn = victim_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.level.item_tables));
        let bare;
        let armor = match worn {
            Some(armor) => armor,
            None => {
                bare = damage::bare_body_armor();
                &bare
            }
        };
        let victim_aim = Vec3::new(
            victim_body.position[0],
            victim_body.position[1],
            vision::eye_height(
                victim_body.position[2],
                victim_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let victim_target = attack::Target {
            aim: victim_aim,
            armor: Some(armor),
            from_rear: Self::shot_from_rear(victim_body.facing_degrees, muzzle, victim_aim),
            resistances: victim_body.resistances,
            health: victim_health,
            vehicle: victim_body.is_vehicle,
        };
        let extra = self.level.unit_inv_extra();
        let resolved = attack::resolve_certain_hit(
            &extra,
            &shooter,
            &victim_target,
            bullet.accuracy_percent,
            distance,
            &mut self.world.rng,
        );
        (resolved, Some(victim))
    }
}
