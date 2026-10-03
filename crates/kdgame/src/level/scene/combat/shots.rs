//! Бой: выстрелы, цена, трассы пуль.

use crate::level::scene::*;

/// M13 (P1-16): a body playing out a trigger pull -- the port's `ShootActivity`, plus the handful
/// of scene-side facts one pull was priced against.
///
/// The state machine itself lives in [`crate::logic::shoot_activity`] and knows nothing about
/// inventories or item tables; everything the scene has to remember BETWEEN frames of one pull is
/// here, and it is deliberately a snapshot: the original prices the pull once (the accuracy goes
/// into the manager's `+0x58` and every bullet compares against that same word) and then spends it.
pub(in crate::level::scene) struct ActiveShot {
    /// The machine. `shooter`/`target` live on it, so nothing here can drift out of step with them.
    pub(in crate::level::scene) activity: shoot_activity::ShootActivity,
    /// Which inventory slot the magazine to debit is in, `None` for a vehicle whose gun is a
    /// `tech.txt` row rather than a held item (`carried::armed_slot`'s own contract). One round per
    /// bullet -- `ShootManagerDetails::AmmoDec`, which fires from inside `sub_5BA800`.
    pub(in crate::level::scene) weapon_slot: Option<usize>,
    /// The mode the pull was started in ([`PopulationPlacement::fire_mode`]).
    pub(in crate::level::scene) fire_mode: accuracy::FireMode,
    /// The shooter's move-point balance AT THE MOMENT the pull was priced, before the debit.
    ///
    /// Every per-bullet [`attack::resolve_pull`] call is handed this rather than the live balance,
    /// because the price is a property of the PULL: the original charges once and never re-asks, and
    /// a per-bullet re-check against the already-debited balance would refuse the second round of
    /// every burst that cost a body its whole budget.
    pub(in crate::level::scene) mp_at_pull: i32,
    /// `sub_546900(shooter, ...)`: the cell the shot was fired from, remembered at the factory and
    /// walked back to in state `1`. Stored as a world position, since that is what
    /// `sub_546BE0` compares (squared planar distance against `RETURN_TOLERANCE`).
    pub(in crate::level::scene) home: [f32; 2],
    /// `ammunition.txt`'s (or the vehicle row's) `hit_effect`, resolved once at the factory --
    /// `items::hit_effect_at_impact`.
    pub(in crate::level::scene) hit_effect: String,
    /// Блок D: `ammunition.txt`'s `trace_effect`, resolved at the SAME factory call.
    ///
    /// The original takes both strings at once (`ShootManager::init`, `sub_5BA9C0`, builds its
    /// `UsualEffectPlayer` with `+4` = `item+140` = `hit_effect` and `+16` = `item+152` =
    /// `trace_effect`), and their order in the struct is the REVERSE of their column order — which
    /// is exactly the pair a port can silently swap and then draw a tracer at the impact point.
    pub(in crate::level::scene) trace_effect: String,
    /// `weapons.txt`'s `shot_sound`/`autoshot_sound`, picked by [`Self::fire_mode`] at the factory.
    pub(in crate::level::scene) shot_sound: String,
    /// Кого смотрит камера, пока идёт выстрел — ответ `CameramanImp` слота 7
    /// (`sub_52AD60`, [`Self::shot_camera_watched`]). Обычно это ЦЕЛЬ выстрела; `None` — слот
    /// ответил `nullptr` (гейт маски либо shoot-чекбоксы), и выстрел играется за кадром.
    /// Старое поле `camera_follows: bool` не различало «камера едет» от «на кого едет» — ровно
    /// это и было дефектом KDR-84.
    pub(in crate::level::scene) watched: Option<usize>,
}

/// ≙ `sub_5BDF90` — подбор отклонения ПЕРВОЙ пули очереди под УЖЕ решённый
/// ПРОМАХ. Функция оригинала не «сыплет» разброс, а ПОДБИРАЕТ отклонение под исход: промах
/// ищет кандидата, который в цель не бьёт; задеть при этом можно только ВРАЖДЕБНОГО и только
/// если стреляет не игрок. Алгоритм, снятый дословно:
///
/// 1. конус = `tan(max_scatter°·π/180)`, умолчание `10°` (`v79 = 10.0`, чтение `WeaponInfo+0x98`);
/// 2. случайный перпендикуляр направления прицела — буквальная арифметика движка
///    (`(y²+z², −x·y, −x·z)`, нормировка; на строго осевом направлении вырождается в ноль —
///    как и арифметика оригинала), повёрнутый на случайный угол `φ ∈ [0, 2π)` вокруг
///    направления (матфункции `sub_4B0950`/`sub_4B07C0` не вскрыты — поворот воспроизведён
///    формулой Родрига, названное отступление);
/// 3. `full = перпендикуляр · конус · |прицел|`;
/// 4. восемь долей `{0..7} · 0.125` от `full` в перемешанном порядке — Fisher-Yates вперёд
///    (`j = rand % (i+1)`); ⚠️ движок крутит `libc rand()`, порт — генератором сцены
///    (`Lehmer::next_below`), генераторы различаются, устройство совпадает;
/// 5. кандидат `k`: направление `normalize(прицел + full·frac_k)`, широкий луч по телам
///    (`sub_51FFD0`, без стрелка). При промахе ГОДЕН: пустой луч (никого) ИЛИ задел
///    ВРАЖДЕБНОГО (`sub_5767A0` ≙ `hostile_between_in`); НЕ ГОДЕН: бьёт в цель, задел
///    кого-то при стрелке отряда игрока (`[ДИЗ 0x5BE402 cmp eax,4]`), задел невраждебного;
/// 6. хвосты: промах без кандидата — исходная случайная дельта (у порта, без визуала
///    направления, — «мимо всех» ⇒ `None`), попадание без кандидата — отклонение 0, пуля
///    ровно в прицел (у порта попадание уже в цель — поведение совпадает).
///
/// Свободная функция (а не метод сцены) существует ради заимствований `fire_one_bullet`:
/// тела стрелка и цели уже заняты, и подбор берёт сцену кусками — `&entities`, `&mut rng`,
/// `&alignment`. Возвращает `(задетый, дистанция до его цилиндра)` — пуля с упавшим в тело
/// лучом попадает в него БЕЗ броска точности (исход пишет трейс,
/// [`attack::resolve_certain_hit`]).
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn scatter_first_miss_in(
    entities: &registry::Registry<Body>,
    rng: &mut Lehmer,
    alignment: &alignment::Alignment,
    shooter_index: usize,
    target_index: usize,
    muzzle: Vec3,
    aim: Vec3,
    cone_deg: f32,
) -> Option<(usize, f32)> {
    let delta = aim - muzzle;
    let len = delta.length();
    if len <= f32::EPSILON {
        return None;
    }
    let dir = delta / len;
    // Перевёрнутый порядок компонент — как в декомпиле (v63[0]=v35, v63[1]=v34, v63[2]=v36);
    // на строго осевом направлении вырождается в ноль — как арифметика оригинала.
    let perp0 = Vec3::new(
        dir.y * dir.y + dir.z * dir.z,
        -(dir.x * dir.y),
        -(dir.x * dir.z),
    );
    let perp_len = perp0.length();
    if perp_len <= f32::EPSILON {
        return None;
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
    let side_is_player = entities
        .entry(shooter_index)
        .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
    // Кандидаты луча — все тела кроме стрелка (цель НЕ исключена: кандидат, бьющий в цель,
    // промаху не годен — это отдельный гейт ниже).
    let candidates: Vec<BodyCandidate> = entities
        .walk(
            registry::ANY_KIND,
            registry::ANY_TEAM,
            registry::PLACE_ON_MAP,
        )
        .filter(|&(number, _)| number != shooter_index)
        .map(|(number, entry)| BodyCandidate {
            id: number as u32,
            base: entry.payload().placement().position,
        })
        .collect();
    for frac_index in order {
        let frac = frac_index as f32 * 0.125;
        let cand = delta + full * frac;
        let clen = cand.length();
        if clen <= f32::EPSILON {
            continue;
        }
        let dir_k = cand / clen;
        match shot::line_of_fire(muzzle, muzzle + dir_k * len, None, &candidates) {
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
                return Some((hit, distance));
            }
            // Пустой луч — годен: пуля уходит мимо всех.
            _ => return None,
        }
    }
    None
}

/// Факты одного прицелившегося выстрела — то, что курсор `Attack` показывает
/// игроку, и ровно то, чем гейтится клик ([`GameScene::fire_between`] ≙ `sub_5B7360`).
pub(in crate::level::scene) struct ShotProbe {
    /// Цена СПУСКА курка (`shot::mp_cost` — за очередь, не за пулю).
    pub(in crate::level::scene) mp_cost: i32,
    /// Длина чистой линии огня, мировые единицы (`sub_5B9540`'s distance).
    pub(in crate::level::scene) distance: f32,
    /// `accuracy::shot_accuracy` — вероятность попадания в целых процентах.
    pub(in crate::level::scene) accuracy_percent: i32,
}

/// Почему [`GameScene::price_shot`] не дал чисел. Отказы, чью строку отказа образ НЕ показывает
/// подсказкой, схлопнуты в [`ShotProbeRefusal::NothingToDo`] — подсказка молчит так же, как
/// молчал бы оригинал, у которого для них читаны только голос/лента, а не строка курсора.
pub(in crate::level::scene) enum ShotProbeRefusal {
    /// Пустой магазин — красная строка `aiu_no_ammo` «Магазин пуст» (`sub_528330`, код `1`).
    NoAmmo,
    /// МП меньше цены режима — красная строка `gf_no_mps` («не хватает ходов!»; тот же
    /// предикат, что гейт 5 курсора взлома: `mp(actor) >= cost || sub_5C3800()`).
    NoMovePoints,
    /// Самострел, мёртвые тела, нет оружия/пула, недоступный режим, перекрытая линия огня —
    /// строки отказа в образе для них не восстановлено, подсказка не врёт числом.
    NothingToDo,
}

impl GameScene {
    /// ≙ шаг 2 `sub_5B9540` (`[ДИЗ 0x5B963D..0x5B9714]`): правило «сквозь кого МОЖНО
    /// стрелять», наложенное на кандидатов линии. У оригинала это гейт первой пули очереди
    /// (`sub_5BA230 → sub_5BDCA0 → sub_5BDB10 → sub_5B9540`, один вызывающий); порт ставит тот
    /// же вопрос на своих выстрельных дверях — и переносит правило ФИЛЬТРОМ: тело, которому
    /// выстрел «не мешает», в кандидаты-блокеры не попадает вовсе.
    ///
    /// * сторона стрелка `4` (отряд игрока) — `[ДИЗ 0x5B9642 cmp eax,4; 0x5B9645 je 0x5B9714]`:
    ///   проверка тел пропускается ЦЕЛИКОМ, ответ «можно» ⇒ кандидатов нет ни одного;
    /// * прочий стрелок — широкий луч `sub_51FFD0` (маска `0x3B0000`): никого не задел — можно;
    ///   задел ВРАЖДЕБНОГО (`sub_5767A0` ≙ [`Self::hostile_between`]) — можно ⇒ враждебные тела
    ///   не блокируют; задел не-враждебного — нельзя ⇒ свои и нейтралы блокируют.
    ///
    /// Геометрия уровня этим правилом не трогается: шаг 1 оригинала — отдельный запрос
    /// (`sub_521180`), у порта его роль играет `LineOfFire::BlockedByGeometry`.
    pub(in crate::level::scene) fn line_bodies_for_shot(
        &self,
        shooter: usize,
        exclude: &[usize],
    ) -> Vec<BodyCandidate> {
        let side_is_player = self
            .entities
            .entry(shooter)
            .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
        self.bodies()
            .filter(|&(index, _)| index != shooter && !exclude.contains(&index))
            // Игроку тела не блокируют вовсе; не-игроку — только те, кто не враждебен ему.
            .filter(|&(index, _)| !side_is_player && !self.hostile_between(shooter, index))
            .map(|(index, placement)| BodyCandidate {
                id: index as u32,
                base: placement.position,
            })
            .collect()
    }

    /// Fire the SELECTED body's weapon at whatever body the cursor is over.
    ///
    /// The first thing in this port that spends the combat arithmetic on live bodies:
    /// Единая фактическая проверка выстрела — `attack::resolve_pull` с НУЛЁМ
    /// выстрелов, тот же вызов-предикат, которым гейтится клик ([`Self::fire_between`], шаг
    /// «ZERO rounds on purpose»): гейты цены режима, МП и линии огня проходят, формула
    /// вероятности считается, ни один жребий НЕ тратится (петля пуль при счётчике 0 не ходит).
    /// Подсказка курсора ([`Self::cursor_hint_lines`]) читает отсюда цену, вероятность и
    /// дистанцию; клик — тот же `resolve_pull`, поэтому отказать они могут только одинаково.
    ///
    /// Сборка входов повторяет [`Self::fire_between`] шаг за шагом (ствол у глаз, броня цели,
    /// кандидаты-блокеры) — это вход, а не вторая копия правил: правила живут в
    /// `attack::resolve_pull`. Разбор [`Self::fire_between`] под `&self`-шов дал бы второй
    /// код-путь всей фабрики ради одной строки подсказки — не оправдано. `&mut` — только потому,
    /// что предикат принимает `&mut Lehmer`; при нуле выстрелов жребий он не бросает.
    #[must_use]
    pub(in crate::level::scene) fn price_shot(
        &mut self,
        shooter_index: usize,
        target_index: usize,
    ) -> Result<ShotProbe, ShotProbeRefusal> {
        // Ровно отказы `fire_between`, в его же порядке, до `resolve_pull`:
        if shooter_index == target_index {
            return Err(ShotProbeRefusal::NothingToDo);
        }
        if self.is_gone(shooter_index) || self.is_gone(target_index) {
            return Err(ShotProbeRefusal::NothingToDo);
        }
        let Some(inv) = self.unit_inv.as_ref() else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.entities, shooter_index),
            Self::body_of(&self.entities, target_index),
        ) else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let Some(health) = target_body.health else {
            return Err(ShotProbeRefusal::NothingToDo);
        };
        let loaded = Self::active_weapon_slot_of(shooter_body, &self.item_tables)
            .map_or(None, |(_, rounds)| rounds);
        if !shot::has_rounds(loaded) {
            // `sub_528330` отвечает кодом `1` — «Магазин пуст» — и фабрика даже не зовётся.
            return Err(ShotProbeRefusal::NoAmmo);
        }
        let fire_mode = shooter_body.fire_mode;
        let muzzle = Vec3::new(
            shooter_body.position[0],
            shooter_body.position[1],
            vision::eye_height(
                shooter_body.position[2],
                shooter_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let aim = Vec3::new(
            target_body.position[0],
            target_body.position[1],
            vision::eye_height(
                target_body.position[2],
                target_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let shooter = attack::Shooter {
            muzzle,
            weapon,
            ammo,
            unit_accuracy: shooter_body.effective_accuracy(),
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: shooter_body.current_mp.unwrap_or(0),
        };
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.item_tables));
        let bare_armor;
        let armor = match worn_armor {
            Some(armor) => armor,
            None => {
                bare_armor = damage::bare_body_armor();
                &bare_armor
            }
        };
        let target = attack::Target {
            aim,
            armor: Some(armor),
            // Множитель «со спины» на вероятность не влияет (он читается только уроном),
            // но считается тем же шагом сборки, что и у клика: вход не должен отличаться.
            from_rear: Self::shot_from_rear(target_body.facing_degrees, muzzle, aim),
            resistances: target_body.resistances,
            health,
        };
        let bystanders: Vec<BodyCandidate> =
            self.line_bodies_for_shot(shooter_index, &[target_index]);
        match attack::resolve_pull(
            inv,
            &shooter,
            &target,
            fire_mode,
            0,
            // п.12: гейт ОЗ боевой (`sub_528330`: отказ только при `ОЗ < цены && бой`);
            // подсказка курсора спрашивает тот же предикат, что и фабрика.
            self.combat_mode,
            Some(&self.world_trace),
            &bystanders,
            &mut self.rng,
        ) {
            Err(rejected) => Err(match rejected {
                attack::ShotRejected::NotEnoughMovePoints { .. } => ShotProbeRefusal::NoMovePoints,
                attack::ShotRejected::Blocked(_) => ShotProbeRefusal::NothingToDo,
            }),
            Ok(pull) => Ok(ShotProbe {
                mp_cost: pull.mp_spent,
                distance: pull.distance,
                accuracy_percent: pull.accuracy_percent,
            }),
        }
    }

    /// `attack::resolve_shot` runs the whole chain (mode cost -> move points -> line of fire ->
    /// accuracy -> hit roll -> zone roll -> armour -> resistance -> HP pool), the move points and
    /// the target's health are written back, and the outcome is logged.
    ///
    /// ⚠️ **The key is this port's own.** The original fires from its bottom-panel weapon buttons,
    /// and what binds them is not recovered; a divergence is recorded rather than a guess dressed
    /// up as a finding.
    ///
    /// Returns `false` when nothing was fired at all, with the reason logged: nothing selected, no
    /// body under the cursor, the shooter holding no weapon, or the shot rejected outright.
    pub(in crate::level::scene) fn fire_at_cursor(&mut self) -> bool {
        // P1-17: `EntityShootManager` is reached only through the skipped input branch --
        // [`Self::player_input_locked`]. Note this is the PLAYER's entry; the AI shoots through
        // [`Self::fire_between`], which is the manager's downstream half and stays reachable.
        if self.player_input_locked() {
            return false;
        }
        let Some(shooter_index) = self.selected else {
            eprintln!(
                "kdr level {}: no body selected to fire with",
                self.level_name
            );
            return false;
        };
        let Some(Pick::Body { id, .. }) = self.cursor_pick else {
            // Глазная доводка 10.09 (владелец): «в оригинале с Ctrl можно кинуть гранату в
            // рандомное место — на то она и граната». Активный предмет метательный, под
            // курсором НЕТ тела (голая земля/геометрия) — бросок идёт В ТОЧКУ курсора
            // (`Pick::point`, слот `+116..124` оригинального пика). В MISS-точку (луч ни во
            // что не попал) не кидаем: прицел оригинала живёт на геометрии уровня.
            if matches!(self.cursor_pick, Some(Pick::Hex { .. }))
                && self
                    .try_body(shooter_index)
                    .and_then(Self::throw_item_slot_of)
                    .is_some()
            {
                let aim = self.cursor_pick.map_or([0.0; 3], |pick| pick.point());
                return self.throw_between(shooter_index, aim);
            }
            eprintln!(
                "kdr level {}: no body under the cursor to fire at",
                self.level_name
            );
            return false;
        };
        self.fire_between(shooter_index, id as usize)
    }

    /// (P1-16): one body ATTACKS another -- **the factory**, `sub_5AE2E0`.
    ///
    /// ⚠️ **This function no longer resolves a shot; it starts one.** Until M13 the whole trigger
    /// pull happened inside this call -- accuracy, every bullet's roll, the damage, the death -- in
    /// a single frame. That is not what the original does, and it is why the 2026-08-09 run had a
    /// body shot dead by nobody visible: with no object left alive across frames, nothing ever asked
    /// the shooter to play its `Shoot`/`Shoot Recoil` clips.
    ///
    /// `sub_5AE2E0` builds a `ShootManager` (loaded with `sub_537FF0`'s round count --
    /// [`shot::rounds_per_pull`]) and a `ShootActivity` (`sub_5BBA80`) and hands the activity over.
    /// Everything after that happens in [`Self::advance_active_shot`], one frame at a time. So this
    /// function keeps exactly the refusals `sub_5B7360` has (`"bad entity"`, `"no weapon or ammo"`,
    /// `"not safe shoot"`), prices the pull once, charges the move points once, and returns.
    ///
    /// The return value is unchanged and so are its callers: `true` means **a shot was started**.
    ///
    /// Split out of [`Self::fire_at_cursor`] so the AI attacks through EXACTLY the same path the
    /// player's own key does ([`crate::logic::ai_turn::AiWorld::fire`]); a second copy of this
    /// would be a second set of rules for the same act.
    ///
    /// M11-fix wave 3: "attacks", not "fires" -- a body holding a GRENADE throws it here instead
    /// ([`Self::throw_between`]), which is the switch `sub_5B6E20` makes on the hands item and the
    /// only way the AI reaches a throw at all.
    ///
    /// **Both branches now read the ACTIVE item.** The shot is
    /// [`Self::body_weapon`] ≙ `sub_516A10(inv, 1)`; the throw below is
    /// `sub_516A10(inv, 772)` ≙ `ThingThrowManager` (`sub_5AE600`), the same `772` the second step
    /// of `AttackCursorMgr` (`sub_571250`/`sub_568EB0`) asks for its throw price. Until this the
    /// throw read the hands ([`crate::logic::carried::grenade_slot`]), so a grenade under the
    /// quick-access cursor was shown on the panel and thrown by nobody, while a grenade in the
    /// hands stole the trigger from a gun the cursor pointed at.
    pub(in crate::level::scene) fn fire_between(
        &mut self,
        shooter_index: usize,
        target_index: usize,
    ) -> bool {
        if target_index == shooter_index {
            eprintln!(
                "kdr level {}: a body cannot fire at itself",
                self.level_name
            );
            return false;
        }
        // Neither end of a shot may be a corpse. The shooter case is the one a live run
        // caught (a dead body kept firing); the target case keeps a killed body from soaking the
        // rest of a turn's ammunition.
        if self.is_gone(shooter_index) {
            eprintln!(
                "kdr level {}: body {shooter_index} is dead and cannot fire",
                self.level_name
            );
            return false;
        }
        if self.is_gone(target_index) {
            eprintln!(
                "kdr level {}: body {target_index} is already dead",
                self.level_name
            );
            return false;
        }
        let Some(inv) = self.unit_inv else {
            eprintln!(
                "kdr level {}: no unit_inv.txt, no shot arithmetic",
                self.level_name
            );
            return false;
        };
        // M11-fix wave 3 (audit F2): **a body whose ACTIVE item is throwable throws it instead of
        // shooting.** That branch is the original's own, not a convenience: `sub_5B6E20` -- the one
        // command the AI issues to attack -- reads one item and switches on `sub_4FB390(item)`,
        // `1` taking the shooting path (`sub_528330`, "not safe shoot") and the throwing bits the
        // other (`sub_528670`, "not safe throw"); both ends converge on `sub_5AE600`, which builds
        // either a `ShootActivity` or a `ThrowActivity` out of the SAME command. Putting the switch
        // here rather than at the key is what gives `crate::logic::ai_turn::AiWorld::fire` the
        // throw for free, through exactly the path the original gives it.
        //
        // The item is [`Self::throw_item_slot_of`] ≙ `sub_516A10(inv, 772)`, not the
        // hands. While the quick-access flag is down the two answers coincide, which is every AI
        // body and every player who never pressed `B`.
        if self
            .try_body(shooter_index)
            .is_some_and(|body| Self::throw_item_slot_of(body).is_some())
        {
            let Some(aim) = self.body_aim_point(target_index) else {
                return false;
            };
            return self.throw_between(shooter_index, aim);
        }
        // Вопрос камеры выстрела — слот 7 `sub_52AD60` ([`Self::shot_camera_watched`]),
        // НЕ ходовый `shows_move_of` (слот 3), как здесь было до 2026-09-05: у оригинала фабрика
        // выстрела `sub_5AE2E0` зовёт именно слот 7 и с ПАРОЙ (стрелок, цель). Спрашивается до
        // любых заимствований полей, потому что читает `&self` как целое.
        let watched = self.shot_camera_watched(shooter_index, Some(target_index));
        if let Some(watched) = watched {
            self.look_at_shown_activity(watched);
        }
        // Заимствование по частям ([`Self::body_of`]): ниже из этой же сцены берутся таблицы
        // предметов, трасса мира и генератор — целиком её занять здесь нельзя.
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.entities, shooter_index),
            Self::body_of(&self.entities, target_index),
        ) else {
            return false;
        };
        // One weapon lookup for both kinds of body -- `Self::body_weapon`.
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            eprintln!(
                "kdr level {}: body {shooter_index} holds no weapon",
                self.level_name
            );
            return false;
        };
        let Some(health) = target_body.health else {
            eprintln!(
                "kdr level {}: body {target_index} has no HP pool to shoot at",
                self.level_name
            );
            return false;
        };
        // M11-fix (audit F4): the magazine. `armed_slot` is `None` for a vehicle -- its gun is a
        // `tech.txt` row, not an inventory item, and the original's own `AmmoDec` visitor reaches
        // the magazine THROUGH the held item, so a body with no held item is not charged a round.
        let (weapon_slot, loaded) =
            match Self::active_weapon_slot_of(shooter_body, &self.item_tables) {
                Some((slot, rounds)) => (Some(slot), rounds),
                None => (None, None),
            };
        if !shot::has_rounds(loaded) {
            // A plain refusal, and deliberately NOT a reload: `sub_528330` answers error code `1`
            // (`aiu_no_ammo`, «Магазин пуст») and nothing on the fire path ever reaches
            // `sub_568A90` -- see `shot::has_rounds`'s own doc. The reload is a separate action,
            // `Self::reload_body` on `KeyE` (`gs_tip_reload` «Перезарядить (E)»; [ДИЗ]
            // `sub_56A420` byte_70DB9A = byte_70DB88[0x12] —
            // docs/audit/recon-reload-and-visibility-keys.md §1). ⚠️ раньше шов звал
            // перезаряжать на `L` — остаток тестового шва M11, к тому времени как L заняла
            // слой зон видимости, подсказка водила владельца куда-то не туда (n.log:745).
            eprintln!(
                "kdr level {}: body {shooter_index}'s weapon is empty (aiu_no_ammo) -- reload it \
                 with `E`; the original does not reload on a dry trigger either",
                self.level_name
            );
            return false;
        }
        // M11-fix (audit F4): the mode this body is on, not the literal `Aimed` two call sites used
        // to pass -- `PopulationPlacement::fire_mode`'s own doc.
        let fire_mode = shooter_body.fire_mode;
        // `sub_537FF0(weapon, mode)` -- `mgr+68`, the ONLY thing that decides how many bullets this
        // pull sends, and therefore how many passes of state 13 the activity makes.
        let rounds_spent = shot::rounds_per_pull(weapon, fire_mode, loaded);
        // M11-fix: resolved HERE, off the shipped tables, and owned -- `items::hit_effect_at_impact`
        // for which of the two sources answers.
        let hit_effect =
            crate::logic::items::hit_effect_at_impact(&shooter_body.tech_hit_effect, ammo)
                .to_owned();
        // Блок D: вторая строка той же пары -- `ShootManager::init` берёт их ОДНИМ вызовом.
        // У ствола колонки трассера нет вовсе, поэтому источник только один -- патрон.
        let trace_effect = ammo.map_or_else(String::new, |ammo| ammo.trace_effect.clone());
        // `autoshot_sound` is a separate shipped column, not the same file under another name.
        let shot_sound = match fire_mode {
            accuracy::FireMode::Autoshot => weapon.autoshot_sound.clone(),
            accuracy::FireMode::Aimed | accuracy::FireMode::Snapshot => weapon.shot_sound.clone(),
        };
        // `sub_546900(shooter, this+4)`: the cell the shot is fired FROM, remembered now and walked
        // back to in state `1`.
        let home = [shooter_body.position[0], shooter_body.position[1]];
        let mp_at_pull = shooter_body.current_mp.unwrap_or(0);
        // Muzzle and aim both sit at eye height, the same point vision already traces between --
        // this port has no barrel bone wired up, and `shot_bone` is an open recon debt.
        let muzzle = Vec3::new(
            shooter_body.position[0],
            shooter_body.position[1],
            vision::eye_height(
                shooter_body.position[2],
                shooter_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let aim = Vec3::new(
            target_body.position[0],
            target_body.position[1],
            vision::eye_height(
                target_body.position[2],
                target_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let shooter = attack::Shooter {
            muzzle,
            weapon,
            ammo,
            unit_accuracy: shooter_body.effective_accuracy(),
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: mp_at_pull,
        };
        // У оригинала «голого» случая нет — при пустом слоте брони `sub_584750`
        // подставляет строку `base` из `armors.txt` (`[ДИЗ 0x58475A..0x58476F]`, [ДАН] `base`:
        // strike 1.0/0.9/0.8/1.5, rear 2.0), поэтому голова непокрытой цели принимает ×1.5, а
        // выстрел со спины ×2.0. [`damage::bare_body_armor`] — её [ДАН]-копия.
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.item_tables));
        let bare_armor;
        let armor = match worn_armor {
            Some(armor) => armor,
            None => {
                bare_armor = damage::bare_body_armor();
                &bare_armor
            }
        };
        // M11-fix: computed, not hardcoded -- `Self::shot_from_rear`.
        let from_rear = Self::shot_from_rear(target_body.facing_degrees, muzzle, aim);
        let target = attack::Target {
            aim,
            armor: Some(armor),
            from_rear,
            resistances: target_body.resistances,
            health,
        };
        // Every OTHER body is a potential blocker on the line -- the shooter and the target
        // themselves must be excluded, which is `shot::line_of_fire`'s own contract.
        // ШАГА «ДОЙДЁТ ЛИ ПУЛЯ» НА ЭТОМ МЕСТЕ БОЛЬШЕ НЕТ. Прежняя редакция гоняла
        // `line_of_fire` здесь и отказывала очередь на геометрии — порт-сторонняя дверь, которой
        // у фабрики `sub_5B71A0` нет: выстрел ставится после ценовых гейтов ВСЕГДА, а стену
        // разбирает полёт пули ([`Self::fire_one_bullet`], KDR-113 «пуля в стену»). Список тел
        // остался для правила «сквозь кого можно стрелять» (`R6`, перенос не закончен):
        // не-враждебное тело стрелка по-прежнему отказывает очереди уже внутри
        // `attack::resolve_pull`.
        // кандидаты-блокеры — ПО ПРАВИЛУ шага 2 `sub_5B9540` (см.
        // [`Self::line_bodies_for_shot`]): стрелок отряда стреляет сквозь любые тела, чужой
        // стрелок — только сквозь враждебных себе.
        let bystanders: Vec<BodyCandidate> =
            self.line_bodies_for_shot(shooter_index, &[target_index]);
        // **ZERO rounds on purpose.** `attack::resolve_pull` runs every gate a pull has (the
        // mode's price, the move points; геометрия линии — НЕ отказ, а исход полёта) and
        // the accuracy formula BEFORE its per-bullet loop, and with a count of zero that loop does
        // not execute -- so the factory refuses exactly where `sub_5B7360` refuses and, crucially,
        // **draws nothing from the PRNG**. The bullets are drawn one at a time, later, in state 13.
        let priced = attack::resolve_pull(
            &inv,
            &shooter,
            &target,
            fire_mode,
            0,
            // п.12: гейт ОЗ боевой (`sub_528330` — см. `attack::resolve_pull`): вне боя
            // фабрика не спрашивает очки и реакционный выстрел не сгорает на NotEnoughMovePoints.
            self.combat_mode,
            Some(&self.world_trace),
            &bystanders,
            &mut self.rng,
        );
        let pull = match priced {
            Err(rejected) => {
                eprintln!(
                    "kdr level {}: shot {shooter_index} -> {target_index} rejected: {rejected:?}",
                    self.level_name
                );
                return false;
            }
            Ok(pull) => pull,
        };
        // M11-fix: what the resolver was told, kept for the test/capture seam --
        // `Self::last_shot_from_rear`'s own doc. Written at the PULL, because that is where the
        // original computes it once for the whole burst.
        self.last_shot_from_rear = Some(from_rear);
        // The three data terms, spelled out in the SHOOT line below: an accuracy number the owner
        // cannot trace back to the weapon and cartridge is a number he has to trust blind.
        // Computed here, off the still-borrowed records.
        let formula = shot_formula(weapon, ammo);
        // The price, once for the pull. `shot::mp_cost` prices the MODE, not the round.
        // п.12: списание — ТОЛЬКО в бою (`sub_518DF0`'s own `sub_5C3800` gate ≙
        // [`movepoints::spend_mp`]'s `mp_accounting_enabled`); вне боя очки не тратятся.
        let combat_billing = self.combat_mode;
        if let Some(body) = self.try_body_mut(shooter_index) {
            body.current_mp = body
                .current_mp
                .map(|mp| movepoints::spend_mp(mp, pull.mp_spent, combat_billing));
        }
        let (shooter_name, target_name) = (
            self.try_body(shooter_index).map_or(String::new(), |body| {
                format!("{}/{}", body.sys_name, body.subteam)
            }),
            self.try_body(target_index).map_or(String::new(), |body| {
                format!("{}/{}", body.sys_name, body.subteam)
            }),
        );
        eprintln!(
            "kdr level {}: SHOOT {shooter_index} ({shooter_name}) -> {target_index} \
             ({target_name}): {rounds_spent} round(s) of {fire_mode:?} at {:.1} units, acc {}% \
             (cone {:.0}\u{b0}, falloff {:.0}), {} MP (camera={})",
            self.level_name,
            pull.distance,
            pull.accuracy_percent,
            formula.cone_angle_degrees,
            formula.accuracy_falloff,
            pull.mp_spent,
            if watched.is_some() {
                "follows"
            } else {
                "hidden"
            },
        );
        // `sub_5BBA80`: state 5, deadline 0, the manager loaded. Replacing whatever was in the slot
        // is what the state bodies do (`crate::logic::activity::ActivitySlot::queue`).
        self.active_shot = Some(ActiveShot {
            activity: shoot_activity::ShootActivity::new(shooter_index, target_index, rounds_spent),
            weapon_slot,
            fire_mode,
            mp_at_pull,
            home,
            hit_effect,
            trace_effect,
            shot_sound,
            watched,
        });
        // Телеметрия headless-прогона: выстрел НАЧАЛСЯ.
        self.note_trace(
            "shot_start",
            Some(shooter_index),
            Some(target_index),
            format!(
                "rounds={rounds_spent} mode={fire_mode:?} distance={:.1}",
                pull.distance
            ),
        );
        // A smaller budget means a smaller reachable area.
        self.invalidate_move_range();
        true
    }

    /// P1-18: one body fires at a POINT -- **`sub_5B71F0`**, the engine's other shot factory.
    ///
    /// Same factory (`sub_5AE2E0`), same activity, same manager, same burst; the mask is
    /// [`shoot_activity::MASK_SHOOT_POINT`] and the target descriptor is built from **the shooter's
    /// own entity id**, which is the whole of the difference and is proved on the bytes in
    /// [`crate::logic::shoot_activity`]'s module doc. So this is [`Self::fire_between`] with the
    /// target half deleted rather than replaced: nothing is aimed at, nothing is damaged, and the
    /// point survives only as the argument of the two gates the original runs it through.
    ///
    /// The gates, in the original's own order:
    ///
    /// * `sub_4714D0` -- "no weapon or ammo". Both halves: a weapon at all, and rounds in it.
    /// * `sub_5283B0` -- can this body reach the point? **Not reproduced**: the engine asks a
    ///   `PassFieldCalcer` this port has no equivalent of. It is the permissive direction and the
    ///   one caller aims 1.7 units from its own feet, so the branch could not fire anyway.
    /// * `sub_5B5D60(shooter, nullptr, point)` -- "not safe shoot", the line of fire, reproduced
    ///   with [`shot::line_of_fire`] against every other body.
    /// * the mode's price and the budget, `attack::resolve_pull`'s own steps 1 and 2, run by hand
    ///   because there is no [`attack::Target`] to build and therefore no pull to resolve.
    ///
    /// Wired from [`Self::bot_repair_shot`], which is
    /// [`crate::logic::ai_bot::BotWorld::shoot_above_self`] -- the ONE caller `sub_5B71F0` has in
    /// the whole engine.
    pub(in crate::level::scene) fn shoot_at_point(
        &mut self,
        shooter_index: usize,
        aim: [f32; 3],
    ) -> bool {
        if self.is_gone(shooter_index) {
            eprintln!(
                "kdr level {}: body {shooter_index} is dead and cannot fire",
                self.level_name
            );
            return false;
        }
        // Тот же слот 7, что и у [`Self::fire_between`], но с целя-тела НЕТ
        // (`sub_5B71F0` строит дескриптор из своего же id): watched = стрелок.
        let watched = self.shot_camera_watched(shooter_index, None);
        if let Some(watched) = watched {
            self.look_at_shown_activity(watched);
        }
        let Some(shooter_body) = self.try_body(shooter_index) else {
            // `"bad entity"` (`0x697B94`).
            return false;
        };
        // `sub_5B23E0` + `sub_4714D0`: `"no weapon or ammo"` (`0x697BB8`). A repair bot is a
        // `tech.txt` vehicle, so this resolves through `tech_weapon` -- `repair_bot`'s row carries
        // `weapons/hcyber` and `24,energy`, which is why the branch is reachable in shipped data at
        // all.
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            eprintln!(
                "kdr level {}: body {shooter_index} holds no weapon (no weapon or ammo)",
                self.level_name
            );
            return false;
        };
        let (weapon_slot, loaded) =
            match Self::active_weapon_slot_of(shooter_body, &self.item_tables) {
                Some((slot, rounds)) => (Some(slot), rounds),
                None => (None, None),
            };
        if !shot::has_rounds(loaded) {
            eprintln!(
                "kdr level {}: body {shooter_index}'s weapon is empty (no weapon or ammo)",
                self.level_name
            );
            return false;
        }
        let fire_mode = shooter_body.fire_mode;
        // `sub_537FF0(weapon, mode)` -- `mgr+68`, one pass of state 13 per round.
        let rounds_spent = shot::rounds_per_pull(weapon, fire_mode, loaded);
        let hit_effect =
            crate::logic::items::hit_effect_at_impact(&shooter_body.tech_hit_effect, ammo)
                .to_owned();
        // Блок D: вторая строка той же пары -- `ShootManager::init` берёт их ОДНИМ вызовом.
        // У ствола колонки трассера нет вовсе, поэтому источник только один -- патрон.
        let trace_effect = ammo.map_or_else(String::new, |ammo| ammo.trace_effect.clone());
        let shot_sound = match fire_mode {
            accuracy::FireMode::Autoshot => weapon.autoshot_sound.clone(),
            accuracy::FireMode::Aimed | accuracy::FireMode::Snapshot => weapon.shot_sound.clone(),
        };
        let home = [shooter_body.position[0], shooter_body.position[1]];
        let mp_at_pull = shooter_body.current_mp.unwrap_or(0);
        let muzzle = Vec3::new(
            shooter_body.position[0],
            shooter_body.position[1],
            vision::eye_height(
                shooter_body.position[2],
                shooter_body.stance == movepoints::Stance::Crouch,
            ),
        );
        // `attack::resolve_pull` steps 1 and 2, by hand: `shot::mp_cost` prices the MODE
        // (для любого ствола и в очереди тоже — отказа «режим недоступен» не существует).
        let needed = shot::mp_cost(weapon, fire_mode);
        if needed > mp_at_pull {
            eprintln!(
                "kdr level {}: body {shooter_index} has {mp_at_pull} MP, needs {needed}",
                self.level_name
            );
            return false;
        }
        // `R6`: и здесь маска ШИРОКАЯ нарочно — тот же порт-сторонний шаг «дойдёт ли пуля», что
        // у [`Self::fire_between`], и с тем же обоснованием (соответствия в оригинале у него нет,
        // а ближайший по смыслу шаг движка ходит широким лучом `sub_51FFD0`, `0x3B0000`). Узкая
        // маска `0x10000` начинается только у самой пули, [`Self::fire_one_bullet`].
        //
        // ⚠️ **`sub_5B5D60` («not safe shoot», `0x697BB8`) кандидатов НЕ отбирает** — прежний
        // комментарий приводил её как объяснение, кого исключать, и это было неверно. Прочитано
        // целиком: она берёт у оружия радиус (`[ДИЗ 0x5B5DD4: mulss xmm0, [0x694AF0]]`), берёт
        // место самого стрелка (`sub_546990`), считает расстояние до точки и отвечает «нельзя»
        // только когда радиус БОЛЬШЕ него (`[ДИЗ 0x5B5E2E: comiss xmm1, xmm0; jbe → можно]`). То
        // есть это «не слишком ли близко», а не отбор тел.
        //
        // Из кандидатов исключён один стрелок: цели здесь нет вовсе, и любое тело на линии
        // действительно оказалось бы под огнём.
        // Те же кандидаты-блокеры по правилу шага 2 `sub_5B9540`.
        let bystanders: Vec<BodyCandidate> = self.line_bodies_for_shot(shooter_index, &[]);
        let lof = shot::line_of_fire(
            muzzle,
            Vec3::new(aim[0], aim[1], aim[2]),
            Some(&self.world_trace),
            &bystanders,
        );
        if !matches!(lof, shot::LineOfFire::Clear { .. }) {
            eprintln!(
                "kdr level {}: shot {shooter_index} -> point blocked: {lof:?} (not safe shoot)",
                self.level_name
            );
            return false;
        }
        if let Some(body) = self.try_body_mut(shooter_index) {
            body.current_mp = body.current_mp.map(|mp| mp - needed);
        }
        eprintln!(
            "kdr level {}: SHOOT {shooter_index} -> point [{:.1}, {:.1}, {:.1}]: {rounds_spent} \
             round(s) of {fire_mode:?}, {needed} MP (camera={})",
            self.level_name,
            aim[0],
            aim[1],
            aim[2],
            if watched.is_some() {
                "follows"
            } else {
                "hidden"
            },
        );
        self.active_shot = Some(ActiveShot {
            activity: shoot_activity::ShootActivity::new_at_point(shooter_index, aim, rounds_spent),
            weapon_slot,
            fire_mode,
            mp_at_pull,
            home,
            hit_effect,
            trace_effect,
            shot_sound,
            watched,
        });
        // Телеметрия headless-прогона: выстрел в ТОЧКУ — цели-тела нет.
        self.note_trace(
            "shot_start",
            Some(shooter_index),
            None,
            format!(
                "rounds={rounds_spent} mode={fire_mode:?} point={:?}",
                [aim[0], aim[1], aim[2]]
            ),
        );
        self.invalidate_move_range();
        true
    }

    /// M13 (P1-16): one frame of [`Self::active_shot`] -- `sub_5BBE30`, slot 1 of vtable `0x697ED4`.
    ///
    /// The machine itself is [`crate::logic::shoot_activity::ShootActivity`]; this is the half that
    /// needs a level. It answers the three questions the original's visitor asks the entity, ticks,
    /// and then carries out whatever the tick ordered:
    ///
    /// * [`ShootOrder::Turn`] -- `sub_547870`, the swing onto the target, on the same
    ///   [`crate::logic::movement::step_turn`] a walk's turn-in-place leg uses;
    /// * [`ShootOrder::Play`] -- `GraphEntity` slot 6, i.e. **the animation**. The anim code becomes
    ///   a `species/*.txt` row through
    ///   [`crate::logic::shoot_activity::anim_action`] and is pushed at the renderer; the clip's own
    ///   length becomes the activity's next deadline, which is what spreads the shot over frames;
    /// * [`ShootOrder::FireOne`] -- `sub_5BA800`, one bullet resolved and put in the air;
    /// * [`ShootOrder::GoHome`] -- `sub_5475E0`, which this port has nothing to do about (see below).
    ///
    /// Then every bullet whose arrival time the clock has passed is applied
    /// ([`Self::apply_bullet_arrival`]) -- `sub_5BA6B0` -> `sub_5BA080`.
    ///
    /// ⚠️ **`GoHome` is a no-op here and that is a divergence, recorded in
    /// `oracle/KNOWN_DIVERGENCES.md`.** In the original the shot can leave the body off its firing
    /// cell and state `1` walks it back; nothing in this port moves a body during a shot, so it is
    /// already home and state `1` lasts exactly one frame -- which is also what the original does
    /// when the body never left.
    pub(in crate::level::scene) fn advance_active_shot(&mut self, dt: f32) {
        let Some((shooter, target)) = self
            .active_shot
            .as_ref()
            .map(|shot| (shot.activity.shooter, shot.activity.target))
        else {
            return;
        };
        // `sub_547630` / `sub_546BE0`, answered off this port's own bodies.
        //
        // ⚠️ A POINT shot answers them without asking. `sub_5B71F0` builds its descriptor from the
        // SHOOTER's own entity id (`0x5b72f0 push esi`), so state `5` computes `atan2` of a body
        // minus itself -- the degenerate case `facing_from_body_to` already reports as `None` and
        // `is_turned_onto` already treats as "aimed". Feeding the POINT in here instead would make
        // the bot swing round to face its own feet, which is a turn the engine never orders.
        let (heading_to_target, turned_onto_target) = match target {
            ShootTarget::Body(index) => (
                self.facing_from_body_to(shooter, index),
                self.is_aimed_at(shooter, index),
            ),
            ShootTarget::Point(_) => (None, true),
        };
        let home = self
            .active_shot
            .as_ref()
            .map_or([0.0, 0.0], |shot| shot.home);
        let at_home = self.try_body(shooter).is_none_or(|placement| {
            let dx = placement.position[0] - home[0];
            let dy = placement.position[1] - home[1];
            dx * dx + dy * dy < shoot_activity::RETURN_TOLERANCE * shoot_activity::RETURN_TOLERANCE
        });
        let clock = self.clock_seconds;
        let Some(mut shot) = self.active_shot.take() else {
            return;
        };
        shot.activity.set_frame(shoot_activity::ShootFrame {
            clock,
            dt,
            heading_to_target,
            turned_onto_target,
            at_home,
        });
        let busy = shot.activity.tick();
        for order in shot.activity.take_orders() {
            match order {
                ShootOrder::Turn { facing } => {
                    if let Some(placement) = self.try_body(shooter) {
                        let current = placement.facing_degrees.to_radians();
                        let (next, _) = movement::step_turn(current, facing, dt, self.anispeed);
                        // ⛔ Through the seam -- see [`Self::set_body_facing`]. This is the writer
                        // the drone was turning through when it fired while drawn facing elsewhere.
                        self.set_body_facing(shooter, next);
                    }
                }
                ShootOrder::Play {
                    code,
                    sets_deadline,
                } => {
                    // A code with no row (`sub_545CF0`'s `fldz` default) plays nothing and, in the
                    // original, hands back `0.0` -- which as a deadline means "act again at once".
                    let Some(action) = shoot_activity::anim_action(code) else {
                        if sets_deadline {
                            shot.activity.set_deadline(0.0);
                        }
                        continue;
                    };
                    // P7: жребий варианта крутится ЗДЕСЬ, один раз на заказ, — тем же
                    // заходом `note_action_played`, что пишет реестр (+0x160 оригинала). Дедлайн
                    // меряется ИМЕННО выбранным клипом: у оригинала слот 6 и есть один вызов —
                    // анимация играет и тем же ответом ставит `+0x58`, «анимация и таймер — один
                    // звонок». Прежний `pool.first()` мерил не тот клип, если ячейка держит
                    // варианты разной длины.
                    //
                    // Ранний выход гейта (`idle::should_restart` == false — заказ не сменил
                    // движение) у оригинала возвращает ПЕРЕДАННЫЕ ЧАСЫ (`sub_448B40`'s own early
                    // exit), т.е. «act again at once» — дедлайн clock+0, а не длина чужого клипа.
                    let switches = self.entities.payload(shooter).map_or(true, |body| {
                        let current = body
                            .playing
                            .as_ref()
                            .map_or(SNAPSHOT_ACTION, |playing| playing.action());
                        crate::logic::idle::should_restart(current, action)
                    });
                    let clip = self.note_action_played(shooter, action);
                    self.pending_shot_action = Some((shooter, action, clip));
                    if sets_deadline {
                        let seconds = if switches {
                            clip.map_or(
                                // Пустая ячейка: вариант выбирает сам инстанс (записанное
                                // расхождение KDR-34 п. 2) — остаётся прежняя оценка пула.
                                self.anim_seconds(shooter, action),
                                |clip| self.anim_seconds_for_clip(shooter, action, clip),
                            )
                        } else {
                            0.0
                        };
                        shot.activity.set_deadline(clock + seconds);
                    }
                }
                ShootOrder::FireOne => self.fire_one_bullet(&mut shot, clock),
                // `sub_5475E0(entity, remembered cell)` -- see this method's own doc.
                ShootOrder::GoHome => {}
            }
        }
        let hit_effect = shot.hit_effect.clone();
        // п.31 аудита (§A8): окно «активность ещё жива» — убийство пулей происходит здесь, а
        // `active_shot` на это время вынут из поля; слушатель смерти спрашивает этот маркер
        // (гейт `sub_633800(entity+48)` оригинала).
        self.shot_arrivals_live = Some(shooter);
        // п.31 аудита (§A8): хвост `sub_5BA080` — рассылка `sub_5BAF80` ПОСЛЕ урона, НА
        // ПУЛЮ: событие `6` (выстрел произведён) с целью МЕНЕДЖЕРА — у порта промах летит
        // «мимо всех» записью без цели, а груз оригинала несёт именно цель активности, и в
        // промахе тоже (`sub_5833B0` говорит «under fire» ЦЕЛИ выстрела, а не результату); событие `1`
        // (взрыв) с тем, КОГО догнала пуля (`0` на промахе — включая рассеянные «мимо всех»).
        let activity_target = match target {
            ShootTarget::Body(index) => Some(index),
            // Прицельный выстрел в точку имени цели не несёт (`sub_5B71F0`) — реплики «бьют
            // по мне» у него не бывает.
            ShootTarget::Point(_) => None,
        };
        for hit in shot.activity.take_arrivals() {
            let hit_body = hit.outcome.hit.then_some(hit.target).flatten();
            self.apply_bullet_arrival(shooter, hit, &hit_effect);
            if let Some(aim) = activity_target {
                self.shoot_snd_player_under_fire(shooter, aim);
            }
            self.shoot_snd_player_explosion(shooter, hit_body, &hit_effect);
        }
        self.shot_arrivals_live = None;
        if busy {
            self.active_shot = Some(shot);
            return;
        }
        // п.31 аудита (§A8): деструктор `ActivityStatusSender` (`sub_5C11D0`) — код
        // сущности `43` с грузом `{1}`: активность закончилась. Автомат `sub_583B20`
        // считает ПРОМАХИ (выстрел по записанной цели без попадания); третий подряд —
        // реплика «critical miss».
        self.shoot_snd_player_activity_finished(shooter);
        eprintln!(
            "kdr level {}: SHOT DONE {shooter} -> {target:?} (camera={}, {} fired)",
            self.level_name,
            if shot.watched.is_some() {
                "follows"
            } else {
                "hidden"
            },
            if shot.activity.has_fired() {
                "something was"
            } else {
                "nothing"
            },
        );
        // Телеметрия headless-прогона: выстрел ЗАКОНЧИЛСЯ (активность отпустила сцену).
        self.note_trace(
            "shot_done",
            Some(shooter),
            match target {
                ShootTarget::Body(index) => Some(index),
                ShootTarget::Point(_) => None,
            },
            format!("fired={}", shot.activity.has_fired(),),
        );
        // The move-range overlay was priced against the pre-shot budget.
        self.invalidate_move_range();
    }

    /// M13 (P1-16): `sub_5BA800` -- ONE bullet leaves the barrel.
    ///
    /// Everything the outcome depends on is decided HERE, at the pull of the trigger: the trace, the
    /// accuracy roll, the zone roll and the damage block, all through
    /// [`attack::resolve_pull`] with a count of exactly one. Only the APPLICATION waits
    /// ([`Self::apply_bullet_arrival`]).
    ///
    /// The move-point budget handed to the resolver is [`ActiveShot::mp_at_pull`], the balance the
    /// pull was priced against -- see that field's own doc for why the live (already debited)
    /// balance would refuse the second round of a burst.
    ///
    /// ⚠️ **The arrival time is the clock itself, and that is a recorded divergence.** The original
    /// asks `EffectPlayer` slot 3 for it (`rec[19] = slot3(from, to)`); which effect player and what
    /// speed is UNRESOLVED. Rather than invent a bullet velocity this takes the original's OWN other
    /// branch -- `if (sub_4037C0() == 0) *((_DWORD *)rec + 19) = dword_70D960;`, the one it uses when
    /// effects are off -- so the bullet lands on the frame after it is fired.
    pub(in crate::level::scene) fn fire_one_bullet(&mut self, shot: &mut ActiveShot, clock: f32) {
        let shooter_index = shot.activity.shooter;
        let target_index = match shot.activity.target {
            ShootTarget::Body(index) => index,
            // `sub_5B71F0`'s record names no target entity -- see [`Self::fire_one_bullet_at_point`].
            ShootTarget::Point(point) => {
                self.fire_one_bullet_at_point(shot, clock, point);
                return;
            }
        };
        let Some(inv) = self.unit_inv else {
            return;
        };
        // Заимствование по частям, как у брата-выстрела выше.
        let (Some(shooter_body), Some(target_body)) = (
            Self::body_of(&self.entities, shooter_index),
            Self::body_of(&self.entities, target_index),
        ) else {
            return;
        };
        let Some((weapon, ammo)) = Self::body_weapon(shooter_body, &self.item_tables) else {
            return;
        };
        let Some(health) = target_body.health else {
            return;
        };
        let muzzle = Vec3::new(
            shooter_body.position[0],
            shooter_body.position[1],
            vision::eye_height(
                shooter_body.position[2],
                shooter_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let aim = Vec3::new(
            target_body.position[0],
            target_body.position[1],
            vision::eye_height(
                target_body.position[2],
                target_body.stance == movepoints::Stance::Crouch,
            ),
        );
        let shooter = attack::Shooter {
            muzzle,
            weapon,
            ammo,
            unit_accuracy: shooter_body.effective_accuracy(),
            sitting: shooter_body.stance == movepoints::Stance::Crouch,
            current_mp: shot.mp_at_pull,
        };
        // Та же подстановка `base`-строки для голой цели, что и в [`Self::fire_at_cursor`]
        // (`[ДИЗ 0x58475A..0x58476F]`, [ДАН] `armors.txt base`).
        let worn_armor = target_body
            .inventory
            .iter_group(crate::logic::death::Group::Body)
            .find_map(|(_, item)| item.armor(&self.item_tables));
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
        };
        // `R6`: САМА ПУЛЯ — узкая маска. `sub_5BDE90` строит трассировщик
        // (`[ДИЗ 0x5BDEC6: push 0x80]`, то есть маска `128`), а конструктор `sub_4993C0` сразу
        // идёт в `sub_5208F0` с третьей маской `0x10000` — [`Self::bodies_on_map`], там разбор.
        // ⇒ сидящий в машине пулю НЕ перехватывает: у оригинала он этому обходу не выдаётся.
        // ⛔ Предикат ④ здесь НЕ применяется, и это не забывчивость: бит `0x20` у маски `128`
        // СНЯТ, то есть пуля бьёт и по телу, из глаз которого смотрит камера
        // ([`shot::TracerMask::skips_camera_body`]).
        //
        // ⚠️ **Геометрия луча выстрела: «уровень глаз» теперь ЧЕСТНЫЙ.** Дуло здесь строится на
        // [`vision::eye_height`] — `z + 1.8` стоя ([ДИЗ sub_581870]; до KDR-107 порт читал
        // ветки псевдокода как сумму и стрелял с `z + 3.8`, из-за чего луч шёл НАД цилиндром
        // наведения `pick::BODY_PICK_HEIGHT` = `1.9` и `shot::line_of_fire` на ровной земле не
        // находило на линии никого — расхождение `R6`, теперь снятое самой правкой глаза).
        // КТО на линии у пули спрашивают [`Self::fire_between`] и эта пуля (у
        // [`Self::ai_can_fire`] вопроса больше нет); у обоих оба конца отрезка на уровне глаз,
        // луч идёт на `1.8`, цилиндр до `1.9` — прохожие на линии находятся.
        // (`shoot_at_point` целит в ТОЧКУ; его единственный вызывающий у игры — робот-ремонтник,
        // стреляющий себе под ноги.)
        let bystanders: Vec<BodyCandidate> = self
            .bodies_on_map()
            .filter(|&(index, _)| index != shooter_index && index != target_index)
            .map(|(index, placement)| BodyCandidate {
                id: index as u32,
                base: placement.position,
            })
            .collect();
        let pull = match attack::resolve_pull(
            &inv,
            &shooter,
            &target,
            shot.fire_mode,
            1,
            // п.12: полёт пули СОЗДАННОГО выстрела (state 13 ≙ `sub_5BA230`) гейта ОЗ не
            // имеет: у оригинала цену спрашивает фабрика (`sub_528330`), а сама активность
            // летит без повторного вопроса — иначе выстрел, принятый фабрикой, сгорал бы тут.
            false,
            Some(&self.world_trace),
            &bystanders,
            &mut self.rng,
        ) {
            Err(rejected) => {
                eprintln!(
                    "kdr level {}: bullet {shooter_index} -> {target_index} not fired: \
                     {rejected:?}",
                    self.level_name
                );
                return;
            }
            Ok(pull) => pull,
        };
        let bullet = match pull.bullets.first().copied() {
            Some(bullet) => bullet,
            None => return,
        };
        // The gun's own shot sound, played AT the muzzle in the 3-D one-shot group -- `sub_5BA440`,
        // the `EffectPlayer` slot 2 call `sub_5BA230` makes on the FIRST pass. One per bullet, which
        // is where the original puts it.
        if !shot.shot_sound.is_empty() {
            let variant = sound::variant_path(&shot.shot_sound);
            self.sound
                .emit_at(sound::GROUP_ONETIME, &variant, muzzle.into());
        }
        // `ShootManagerDetails::AmmoDec`, once per `sub_5BA800` -- so a burst debits exactly as many
        // rounds as it resolves bullets, by construction rather than by two numbers agreeing.
        if let Some(slot) = shot.weapon_slot {
            if let Some(body) = self.try_body_mut(shooter_index) {
                carried::spend_rounds(&mut body.inventory, slot, 1);
            }
        }
        // **«пуля в стену».** Очередь, чья линия упёрлась в геометрию, теперь
        // СТАРТУЕТ (гейта у фабрики нет — см. доку [`Self::ai_can_fire`] и `attack::resolve_pull`),
        // и исход каждой её пули решает полёт: трасса до точки удара, звук, патрон израсходован,
        // урона цели НЕТ. Ровно так у оригинала живёт выстрел «в упор в стену»: фабрика ставит
        // его, пуля застревает в геометрии (`sub_5BA230` → `sub_5B9540`), ни бросков, ни попадания.
        // Запись прилёта — та же, что у исхода 4 (стекло): цель `None`, точка — точка удара,
        // исход-промах; разброс KDR-28 не подбирается (стене отклонение не нужно), до стекла
        // пуля уже не доходит — статическая геометрия ближе.
        if let shot::LineOfFire::BlockedByGeometry { point, .. } = pull.line {
            let tracer = shot.trace_effect.clone();
            let arrive_at = self.play_tracer_effect(&tracer, muzzle.into(), point.to_array());
            eprintln!(
                "kdr level {}: bullet {shooter_index} -> {target_index} died in the level \
                 geometry at [{:.1}, {:.1}, {:.1}] -- no damage, round spent",
                self.level_name, point[0], point[1], point[2],
            );
            shot.activity.push_bullet(shoot_activity::PendingHit {
                arrive_at,
                target: None,
                point: point.to_array(),
                outcome: bullet,
            });
            return;
        }
        // ПЕРВАЯ пуля очереди с ПРОМАХОМ подбирает отклонение по `sub_5BDF90`
        // (`[ДИЗ 0x5BE3C9..0x5BE458]`) — у оригинала это происходит ВНУТРИ трейса первой
        // пули, до её полёта. Кандидат, упёршийся во враждебное тело, отправляет пулю в
        // ЗАДЕТОГО — исход пишет трейс, без броска точности (`attack::resolve_certain_hit`);
        // пустой кандидат и хвост «все восемь не годны» оставляют пулю мимо всех. Дальнейшие
        // пули очереди летят по уже посчитанному направлению ([ПСК sub_5BA230]: счётчик 1 —
        // `sub_5BDCA0`, иначе `sub_5BDE90` напрямую) — у порта это исход `bullet` без изменений.
        //
        // ⚠️ Стрелок строится ЗАНОВО из живого реестра, а не переиспользуется: `body_weapon`
        // объединяет времена жизни тела и таблиц, и старый заём продлевал бы immutable borrow
        // `self.entities` за `play_tracer_effect`/`spend_rounds` выше.
        // P7: «первая» — по УСТОЙЧИВОМУ счётчику записей (`sub_5BA230`'s
        // `[edi+0x38]`), а не по пустоте `in_flight`: насос удаляет прилетевшие записи, и после
        // прилёта первой пули очередь снова выглядела пустой — следующая пуля заново проходила
        // first-ветку (повторный подбор направления, лишние броски RNG).
        let first_bullet = shot.activity.manager.take_bullet_ordinal() == 1;
        let (bullet, stray_target) = if first_bullet && !bullet.hit {
            let fresh_shooter = Self::body_of(&self.entities, shooter_index).and_then(|body| {
                Self::body_weapon(body, &self.item_tables).map(|(weapon, ammo)| attack::Shooter {
                    muzzle,
                    weapon,
                    ammo,
                    unit_accuracy: body.effective_accuracy(),
                    sitting: body.stance == movepoints::Stance::Crouch,
                    current_mp: shot.mp_at_pull,
                })
            });
            let cone_deg = fresh_shooter
                .as_ref()
                .map_or(10.0, |shooter| attack::cone_angle_degrees(shooter.weapon));
            // P7, приёмочный шов: сам факт подбора направления. Очередь из N пуль
            // с промахами обязана насчитать РОВНО ОДИН такой заход.
            self.scatter_picks += 1;
            let stray = scatter_first_miss_in(
                &self.entities,
                &mut self.rng,
                &self.alignment,
                shooter_index,
                target_index,
                muzzle,
                aim,
                cone_deg,
            );
            match (fresh_shooter, stray) {
                (Some(shooter), Some((victim, distance))) => {
                    // Target по ЗАДЕТОМУ: его броня/тыл/сопротивления/пул — как у цели выше.
                    let mut resolved = (bullet, None);
                    if let (Some(victim_body), Some(victim_health)) = (
                        Self::body_of(&self.entities, victim),
                        Self::body_of(&self.entities, victim).and_then(|body| body.health),
                    ) {
                        let worn = victim_body
                            .inventory
                            .iter_group(crate::logic::death::Group::Body)
                            .find_map(|(_, item)| item.armor(&self.item_tables));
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
                            from_rear: Self::shot_from_rear(
                                victim_body.facing_degrees,
                                muzzle,
                                victim_aim,
                            ),
                            resistances: victim_body.resistances,
                            health: victim_health,
                        };
                        resolved = (
                            attack::resolve_certain_hit(
                                &shooter,
                                &victim_target,
                                bullet.accuracy_percent,
                                distance,
                                &mut self.rng,
                            ),
                            Some(victim),
                        );
                    }
                    resolved
                }
                _ => (bullet, None),
            }
        } else {
            (bullet, None)
        };

        // «исход 4»: трасса от дула к цели ловит меш целого destructible-объекта
        // ДО тела ([ДИЗ] исход трассы «4 = именованный объект»): СТЕКЛО ломается
        // ([`Self::destroy_object`], точка пересечения — точка удара для разлёта), урон
        // телу НЕ наносится, пуля израсходована (прилёт БЕЗ цели — тот же вид записи, что
        // у точки прилёта; разрушенное имя в AABB-поиск прилёта больше не попадает).
        // Линия огня НЕ различает исход 4 (расхождение — `KNOWN_DIVERGENCES.md`): прицел
        // сквозь стекло разрешён, перехват — только у летящей пули.
        //
        // P7: трассер (`EffectPlayer` слот 3, `sub_5BA690`) идёт ПОСЛЕ выбора
        // задетого тела и перехвата мешом — к ФАКТИЧЕСКОМУ концу трассы, а не всегда в
        // исходный прицел: у оригинала трасса первой пули уже развёрнута подбором KDR-28,
        // и рисуемый путь обязан совпадать с решённым исходом. Заодно тем же вызовом
        // (`sub_49F010`, §6.1) снимается АБСОЛЮТНОЕ время прилёта — оно целиком едет в
        // поле записи `+0x4C`, `now` второй раз не прибавляется; нет системы/слоя — 0,
        // «мгновенно».
        let tracer = shot.trace_effect.clone();
        let aim_point = [aim.x, aim.y, aim.z];
        let glass = self.destructible_mesh_hit(muzzle.into(), aim_point);
        let tracer_to = glass
            .as_ref()
            .map(|(_, point)| *point)
            .or_else(|| {
                stray_target
                    .and_then(|victim| self.try_body(victim))
                    .map(|victim| {
                        [
                            victim.position[0],
                            victim.position[1],
                            vision::eye_height(
                                victim.position[2],
                                victim.stance == movepoints::Stance::Crouch,
                            ),
                        ]
                    })
            })
            .unwrap_or(aim_point);
        let arrive_at = self.play_tracer_effect(&tracer, muzzle.into(), tracer_to);
        if let Some((name, point)) = glass {
            eprintln!(
                "kdr level {}: bullet {shooter_index} -> {target_index} caught by object \
                 {name:?} (исход 4) at [{:.1}, {:.1}, {:.1}] -- тело без урона, пуля израсходована",
                self.level_name, point[0], point[1], point[2],
            );
            self.destroy_object(&name, "bullet", Some(point));
            shot.activity.push_bullet(shoot_activity::PendingHit {
                arrive_at,
                target: None,
                point,
                outcome: attack::BulletResolved {
                    roll: None,
                    accuracy_percent: bullet.accuracy_percent,
                    distance: bullet.distance,
                    hit: false,
                    zone: None,
                    damage: None,
                    reaction: None,
                },
            });
            return;
        }

        shot.activity.push_bullet(shoot_activity::PendingHit {
            arrive_at,
            target: stray_target.or(Some(target_index)),
            // Точка прилёта -- прицел цели на момент спуска: пуля, промахнувшаяся мимо
            // тела (и мимо стреляного), у оригинала ловится объектом по исходу трассы,
            // у порта -- габаритом вокруг этой точки.
            point: [aim.x, aim.y, aim.z],
            outcome: bullet,
        });
    }

    /// P1-18: `sub_5BA800` for a POINT shot -- the same call, on a record that names no target.
    ///
    /// `sub_5BA800` does not branch on the descriptor at all: it decrements `mgr+68`, copies the aim
    /// structure (`sub_5B9AA0`), hands it to `sub_5BA230` (which traces, fills the 92-byte record
    /// and pushes it onto the in-flight list) and then runs `ShootManagerDetails::AmmoDec` unless
    /// `mgr+104` is set -- and `0x10085` does not carry `0x40000`, so **a point shot spends its
    /// rounds like any other**. All of that is reproduced here.
    ///
    /// What is NOT reproduced is the outcome. `sub_5BA230` writes a code into `rec+80` and
    /// `sub_5BA080` switches on it across six arms, each calling a slot of the singleton
    /// `sub_5228E0()` **with the target entity**; there is no target entity here, and which of the
    /// six codes a trace that ends inside the shooter's own cell produces is UNRESOLVED. So this
    /// port puts a bullet in the air with an outcome that hits nothing and, at arrival, applies
    /// nothing. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// ⚠️ **No draw is taken from the generator either.** The original rolls (`sub_5BDF90` is inside
    /// the trace), so a port that consumed a draw here and one that does not are both wrong; not
    /// drawing is the one of the two that cannot silently shift every LATER shot's roll by a
    /// fabricated amount.
    pub(in crate::level::scene) fn fire_one_bullet_at_point(
        &mut self,
        shot: &mut ActiveShot,
        clock: f32,
        point: [f32; 3],
    ) {
        let shooter_index = shot.activity.shooter;
        let Some(muzzle) = self.body_aim_point(shooter_index) else {
            return;
        };
        // `sub_5BA440` -- the `EffectPlayer` slot 2 call `sub_5BA230` makes on the first pass. It is
        // upstream of the outcome, so it plays for a point shot exactly as it does for any other,
        // and it is the thing that makes a repair bot AUDIBLE.
        if !shot.shot_sound.is_empty() {
            let variant = sound::variant_path(&shot.shot_sound);
            self.sound.emit_at(sound::GROUP_ONETIME, &variant, muzzle);
        }
        if let Some(slot) = shot.weapon_slot {
            if let Some(body) = self.try_body_mut(shooter_index) {
                carried::spend_rounds(&mut body.inventory, slot, 1);
            }
        }
        eprintln!(
            "kdr level {}: bullet {shooter_index} -> point [{:.1}, {:.1}, {:.1}] (no target \
             entity: sub_5B71F0's descriptor names the shooter)",
            self.level_name, point[0], point[1], point[2],
        );
        // «исход 4»: тот же перехват мешем, что и у выстрела по телу — сегмент
        // дуло → точка прицела, ближайший целый destructible ДО точки. Пуля израсходована
        // стеклом: прилёт переносится в ТОЧКУ ПЕРЕСЕЧЕНИЯ (за стекло она уже не летит).
        if let Some((name, hit_point)) = self.destructible_mesh_hit(muzzle, point) {
            eprintln!(
                "kdr level {}: bullet {shooter_index} -> point caught by object {name:?} \
                 (исход 4) at [{:.1}, {:.1}, {:.1}]",
                self.level_name, hit_point[0], hit_point[1], hit_point[2],
            );
            self.destroy_object(&name, "bullet", Some(hit_point));
            shot.activity.push_bullet(shoot_activity::PendingHit {
                arrive_at: clock,
                target: None,
                point: hit_point,
                outcome: attack::BulletResolved {
                    roll: None,
                    accuracy_percent: 0,
                    distance: 0.0,
                    hit: false,
                    zone: None,
                    damage: None,
                    reaction: None,
                },
            });
            return;
        }
        shot.activity.push_bullet(shoot_activity::PendingHit {
            arrive_at: clock,
            target: None,
            // Точка прилёта -- сама точка прицела: сюда пуля трассируется у оригинала,
            // и здесь же её ловит разрушаемый объект (`apply_bullet_arrival`).
            point,
            outcome: attack::BulletResolved {
                roll: None,
                // A point shot has no target to roll against; the numbers are placeholders the
                // arrival path never reads (`target: None` returns before the log).
                accuracy_percent: 0,
                distance: 0.0,
                hit: false,
                zone: None,
                damage: None,
                reaction: None,
            },
        });
    }
}
