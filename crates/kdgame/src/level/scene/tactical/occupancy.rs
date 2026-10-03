//! Тактика: занятость клеток, следы тел, раздавливание, огонь на клетках.

use crate::level::scene::*;

impl GameScene {
    /// Which entity number (if any) currently stands on each hex --
    /// [`PassField::compute`]/[`PassField::border`]'s `occupant` closure's data source, so a
    /// placed body actually blocks the wave flood the way requirement 6 of the task brief asks
    /// ("проведи её в `PassField::compute`, чтобы тела блокировали путь"). The port's own body
    /// identifier is simply НОМЕР СУЩНОСТИ (`R4a1`), cast
    /// to `u32` (`PassField::compute`'s own signature) -- и это больше не «ближайшая доступная
    /// замена», а тот самый номер, который у оригинала лежит внутри сущности
    /// (`[ДИЗ 0x516F35: mov [ecx+4], eax]`).
    ///
    /// ⚠️ **`R4a1b`: «вектор не меняется после загрузки» — снятая правда.** `disappear` освобождает
    /// номер, `spawnz` его занимает заново. Уникальность на время ОДНОГО счёта `PassField` при
    /// этом уцелела, и это всё, чего требует контракт `occupant`: карта занятости строится заново
    /// на каждый промах кеша [`Self::anchored_overlay`], а мир между её постройкой и её
    /// потреблением не меняется.
    ///
    /// Built once per [`Self::anchored_overlay`] cache miss (i.e. on an anchor change, not on
    /// every call -- an earlier revision built this fresh on every `grid_overlay_layers` call,
    /// which meant every mouse move re-allocated it; `AnchoredOverlay`'s own doc has the full
    /// review finding this was one symptom of) -- a `Vec<Option<u32>>` sized to the grid is a few
    /// KB even on the largest shipped map (`cybercenter.grid`, 8134 hexes), so the allocation
    /// itself was never the expensive part; the wasted `PassField::compute` flood that consumed it
    /// was.
    ///
    /// **[`Section::Traders`] больше НЕ исключается.**
    ///
    /// Исключение стояло здесь и ещё в двух местах ([`Self::update_cursor_pick`],
    /// [`Self::use_approach_goal`]'s соседний гейт), и держалось на одном утверждении: «торговец не
    /// рисуется вовсе». Утверждение перестало быть верным — торговец рисуется как всякое другое
    /// тело (`load_population`'s own doc), — и замер владельца показал, чем это исключение было на
    /// самом деле: Сам-Ли стоит на карте, но игрок проходит сквозь него и не может заговорить.
    ///
    /// Правило, ради которого исключение заводилось, при этом уцелело: маршрут, наведение и
    /// отрисовка обязаны отвечать про одно и то же тело одинаково. Раньше их мирили тем, что
    /// торговца нет нигде; теперь — тем, что он есть везде.
    #[must_use]
    pub(in crate::level::scene) fn occupancy_by_hex(&self) -> Vec<Option<u32>> {
        let Some(grid) = self.grid.as_ref() else {
            return Vec::new();
        };
        let mut occupancy = vec![None; grid.hexes.len()];
        // **`R7`: обход УЗКИЙ — только тела, стоящие на карте сами.** `[ДИЗ 0x517367:
        // test byte ptr [esi+0xa], 1]` — покадровая синхронизация (`sub_50FC80` → `sub_517360`)
        // пишет тело в клетку сетки (`sub_547930`) только при взведённом бите `0x10000`
        // (`registry::PLACE_ON_MAP`; байт `+0xA` — это третий байт слова `+8`, а его бит 0 и есть
        // бит 16 слова). Пассажир внутри носителя несёт `0x20000` и клетку НЕ занимает — до этой
        // правки занимал, потому что обход был широким.
        // (прогон 09.09): здесь опять стоял широкий [`Self::bodies`] (`ANY_PLACE`) —
        // широким его сделал позже чей-то рефакторинг обхода, и севший в машину боец снова держал
        // свою прежнюю клетку (`a_passenger_inside_a_carrier_stops_holding_its_own_cell`,
        // красный с 64dbc4f). Узкий обход — [`Self::bodies_on_map`].
        for (index, placement) in self.bodies_on_map() {
            // A corpse does not block a route. The original walks over its dead -- and this
            // port must not let a body killed in a doorway seal a level shut.
            //
            // `R4e`: подпись переписана, прежняя протухла. После `R4c` обычная смерть СНИМАЕТ
            // запись, вещи роняет (`crate::logic::death::die_over_hex`), а труп переезжает в свой
            // дом (`Self::corpses`) — то есть до этого обхода мёртвое тело обычно уже не доходит.
            // Проверка тем не менее нужна и не является перестраховкой: `[ДИЗ 0x582164: xor al,al]`
            // `FeralCarDeathStrategy` отвечает `0`, и ТАКАЯ сущность после гибели в реестре
            // остаётся — вот её этот обход и обязан пропустить.
            if placement.is_gone() {
                continue;
            }
            for hex in Self::footprint_hexes(grid, placement) {
                let Some(slot) = occupancy.get_mut(hex) else {
                    continue;
                };
                // First writer wins on a hex two bodies somehow share (see
                // `docs/bugs/2026-08-01-overlapping-characters.md`: the corpus invariant is
                // "never happens" on shipped data, but this must not panic if it ever did) --
                // either occupant still blocks the hex, which is the only property `compute`'s
                // wave flood actually reads. M10 made this case ordinary rather than exceptional:
                // two large vehicles parked three cells apart genuinely share ring cells, and the
                // engine's own `sub_55B580` resolves that the same way, by overwriting.
                if slot.is_none() {
                    *slot = Some(index as u32);
                }
            }
        }
        occupancy
    }

    /// Клетки ПОЛОСЫ корпуса для перехода `from →dir` (без проверки занятости) — геометрия
    /// `sub_55C860`/`sub_55C8F0`; [`Self::cut_path_at_swept_blockade`] применяет её к пути.
    pub(in crate::level::scene) fn hull_strip_hexes(
        &self,
        walker: usize,
        from: usize,
        dir: usize,
    ) -> Vec<usize> {
        let Some(grid) = self.sealed_grid.as_ref() else {
            return Vec::new();
        };
        let rings = self
            .try_body(walker)
            .map_or(0, |placement| placement.footprint_rings);
        let Some((fx, fy)) = grid.coords(from) else {
            return Vec::new();
        };
        if rings == 1 {
            // `sub_55C860`: соседи в dir-1, dir, dir+1 (6-роза).
            let edges = crate::logic::grid::EDGES;
            [(dir + edges - 1) % edges, dir, (dir + 1) % edges]
                .iter()
                .filter_map(|&d| {
                    crate::logic::hex::neighbour(fx, fy, d).and_then(|(qx, qy)| grid.index(qx, qy))
                })
                .collect()
        } else if rings >= 2 {
            // `sub_55C8F0`: пять последовательных клеток 12-розы.
            const ROSE12: [[(i32, i32); 12]; 2] = [
                [
                    (2, 0),
                    (1, 1),
                    (1, 2),
                    (0, 2),
                    (-1, 2),
                    (-2, 1),
                    (-2, 0),
                    (-2, -1),
                    (-1, -2),
                    (0, -2),
                    (1, -2),
                    (1, -1),
                ],
                [
                    (2, 0),
                    (2, 1),
                    (1, 2),
                    (0, 2),
                    (-1, 2),
                    (-1, 1),
                    (-2, 0),
                    (-1, -1),
                    (-1, -2),
                    (0, -2),
                    (1, -2),
                    (2, -1),
                ],
            ];
            let parity = fy & 1;
            let k = |index: i32| ((index + 12) % 12) as usize;
            let dir2 = 2 * dir as i32;
            [
                ROSE12[parity][k(dir2 - 2)],
                ROSE12[parity][k(dir2 - 1)],
                ROSE12[parity][k(dir2)],
                ROSE12[parity][k(dir2 + 1)],
                ROSE12[parity][k(dir2 + 2)],
            ]
            .iter()
            .filter_map(|&(dx, dy)| {
                let nx = fx as i64 + i64::from(dx);
                let ny = fy as i64 + i64::from(dy);
                if nx < 0 || ny < 0 {
                    return None;
                }
                grid.index(usize::try_from(nx).ok()?, usize::try_from(ny).ok()?)
            })
            .collect()
        } else {
            Vec::new()
        }
    }

    /// «доехал и встал»: ПОЛОСА корпуса — постфильтр пути ≙ предикат `sub_55AD30`.
    ///
    /// Переход `from →dir` запрещён, когда хоть одна клетка полосы занята телом, НЕ враждебным
    /// ходоку-игроку. Полоса — таблицы самого образа (`dword_703FB0/703FB4`, `dword_704010/
    /// 704014/704018/70401C`, сняты с копии kdgame.exe):
    /// - `small` (`footprint_rings == 1` → `sub_55C860`): три клетки — соседи исходной в
    ///   направлениях `dir-1`, `dir`, `dir+1` (6-роза);
    /// - `large`/`huge` (`rings == 2` → `sub_55C8F0`): пять клеток 12-розы — поперечный веер на
    ///   1–2 клетки вперёд: индексы `2dir-2`, `2dir-1`, `2dir`, `2dir+2` и «дальняя»
    ///   (`704018/70401C`) при `2dir`;
    /// - `tiny`/пешеход (`rings == 0`): только клетка входа — её уже проверила волна.
    ///
    /// Путь обрезается ДО первого запрещённого перехода: машина «доехала и встала» перед
    /// препятствием. Волна о полосе не знает (её предикат не видит направления) — постфильтр
    /// вместо объезда режет; расхождение записано в KNOWN_DIVERGENCES.
    pub(in crate::level::scene) fn cut_path_at_swept_blockade(
        &self,
        walker: usize,
        path: Vec<usize>,
    ) -> Vec<usize> {
        let Some(placement) = self.try_body(walker) else {
            return path;
        };
        if placement.footprint_rings == 0 {
            return path;
        }
        let Some(grid) = self.sealed_grid.as_ref() else {
            return path;
        };
        let occupancy = self.occupancy_by_hex();
        let walker_is_player_side = self
            .entities
            .entry(walker)
            .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
        // Клетка полосы свободна: пуста, занята самим ходоком или (ходок — игрок) враждебным
        // телом («давить врагов», хвост `sub_55C3F0`).
        let swept_clear = |hexes: &[usize]| -> bool {
            hexes.iter().all(|&hex| {
                let Some(&Some(occupant)) = occupancy.get(hex) else {
                    return true;
                };
                occupant as usize == walker
                    || (walker_is_player_side && self.hostile_between(walker, occupant as usize))
            })
        };
        let mut from = placement.hex;
        for (step, &next) in path.iter().enumerate() {
            let (fx, fy) = grid.coords(from).expect("клетка пути валидна");
            let (nx, ny) = grid.coords(next).expect("клетка пути валидна");
            // Направление перехода в 6-розе — по смещению соседа.
            let Some(dir) = (0..crate::logic::grid::EDGES).find(|&dir| {
                crate::logic::hex::neighbour(fx, fy, dir)
                    .is_some_and(|(qx, qy)| qx == nx && qy == ny)
            }) else {
                break;
            };
            let strip = self.hull_strip_hexes(walker, from, dir);
            if !swept_clear(&strip) {
                eprintln!(
                    "kdr level {}: body #{walker}: the hull strip is blocked at step {step} \
                     (hex {from} -> {next}) -- cutting the route short, \"доехал и встал\" \
                     (sub_55AD30)",
                    self.level_name
                );
                return path[..step].to_vec();
            }
            from = next;
        }
        path
    }

    /// «давить врагов» ≙ `PassDrv` (`sub_5BF570`, vtable `0x698028`, разбор в
    /// `docs/audit/2026-09-09-kdr144-vehicle-sweep-and-ranover.md` §2): звено Driver-цепочки
    /// MoveActivity, на ходу проверяющее клетки СТОПЫ корпуса.
    ///
    /// Правила оригинала: оккупант-техника — СТОП (не давится); самодвижущаяся машина (робот,
    /// `[VehicleInfo+0x34]==1`, `sub_517300`) — не давит вовсе; машина игрока давит только
    /// врагов (`sub_576A80`; нейтралы — СТОП); гибель — `sub_518BC0(жертва, МАШИНА)`
    /// `[ДИЗ 0x5BF715..0x5BF71F]`: гарантированное выбытие БЕЗ урона, ОЗ не читаются.
    /// Отвечает `true`, когда движение должно ОСТАНОВИТЬСЯ («доехал и встал» перед не-давимым).
    ///
    /// Порт зовёт это на каждой ВОШЕДШЕЙ клетке, по всем клеткам габарита новой позиции
    /// (стопа путевой точки); пеший и `tiny`-робот сюда не попадают (`footprint_rings == 0`).
    pub(in crate::level::scene) fn crush_enemies_under(
        &mut self,
        walker: usize,
        centre_hex: usize,
    ) -> bool {
        let Some(placement) = self.try_body(walker) else {
            return false;
        };
        if placement.footprint_rings == 0 || placement.is_robot {
            return false;
        }
        let Some(grid) = self.grid.clone() else {
            return false;
        };
        let mut hull = placement.clone();
        hull.hex = centre_hex;
        let under: Vec<usize> = Self::footprint_hexes(&grid, &hull)
            .into_iter()
            .filter_map(|hex| self.occupancy_by_hex().get(hex).copied().flatten())
            .map(|occupant| occupant as usize)
            .filter(|&occupant| occupant != walker)
            .collect();
        let mut halt = false;
        for victim in under {
            // Техника не давится ВООБЩЕ — стоп (какая бы сторона ни была).
            if self
                .try_body(victim)
                .is_some_and(|victim| victim.section == Section::Vehicles)
            {
                halt = true;
                continue;
            }
            if !self.hostile_between(walker, victim) {
                // Мирный/свой под стопой — не давится, машина останавливается.
                halt = true;
                continue;
            }
            eprintln!(
                "kdr level {}: body #{walker} runs over hostile #{victim} around hex \
                 {centre_hex} -- crushed, guaranteed (PassDrv sub_5BF570)",
                self.level_name
            );
            self.retire_dead_body(victim, true, Some(walker));
        }
        halt
    }

    /// ≙ тик опасной зоны `PassDrv` (слот 3 `sub_5BF2B0`, разбор в
    /// `docs/audit/2026-09-09-kdr50-fire-disc-and-damage.md` §3): вызывается на каждом
    /// ВОШЕДШЕМ шаге маршрута. Тело смотрит клетку под собой (`cell+0x2C` ≙
    /// [`EffectManager::fire_amount_at`]); если клетка горит и слово активности несло бит
    /// «разрешение урона зоны» ([`activity::DRV_ZONE_DAMAGE`], бит 4 флаг-слова `PassDrv` —
    /// [`ActiveMovement::zone_damage`]), счётчик `strategy[+88]`
    /// ([`PopulationPlacement::fire_steps`]) инкрементируется, и КАЖДЫЙ ПЯТЫЙ шаг наносит
    /// урон `amount` (RiskSiteImp+4 — сумма flame-пары взрыва-поджигателя) типом 6 = flame
    /// ([ДИЗ] `sub_584A50`: величина из слота 1 источника `sub_516700` = `fld [ecx+4]`,
    /// тип захардкожен) — по существующему damage-пути: резист flame из `people.txt`
    /// ([`damage::route`]), flame НЕ входит в порог разрыва тела.
    ///
    /// Урон ТОЛЬКО за шаги: стоящее в огне тело не горит — отдельной ветки «начала хода в
    /// огне» в `sub_5BF2B0` нет. Счётчик живёт на теле, а не на маршруте: 5 шагов по огню
    /// двумя разными прогулками дают тот же один урон, что одна пятишаговая.
    pub(in crate::level::scene) fn scorch_walker_on_fire(
        &mut self,
        walker: usize,
        hex: usize,
        zone_damage: bool,
    ) {
        if !zone_damage {
            return;
        }
        let Some(amount) = self.effects.fire_amount_at(hex) else {
            return;
        };
        let Some(placement) = self.try_body_mut(walker) else {
            return;
        };
        let Some(health) = placement.health else {
            return;
        };
        placement.fire_steps = placement.fire_steps.wrapping_add(1);
        if placement.fire_steps % 5 != 0 {
            return;
        }
        let resistances = placement.resistances;
        // Flame доходит до пула здоровья после сопротивления — другой исход на этом пути
        // недостижим (см. заметку «UnmodelledPool» у `blast::deliver`).
        let crate::logic::damage::DamageOutcome::Health(points) =
            damage::route(amount, crate::logic::items::DamageType::Flame, resistances)
        else {
            return;
        };
        let before = health.current;
        let mut after = health;
        after.apply_delta(-points);
        let died = after.is_dead();
        let placement = self.body_mut(walker);
        placement
            .stat_penalties
            .after_health_change(after.current - before, after);
        placement.health = Some(after);
        // п.24 аудита: раны — в живые каналы (`sub_526BE0` рядом с `sub_526B50`).
        let fire_steps = placement.fire_steps;
        self.wound_channels_after_health_change(walker, after.current - before, after);
        eprintln!(
            "kdr level {}: body #{walker} crossed burning hex {hex} -- fire step {fire_steps}, \
             {points} flame damage, hp {before} -> {}{}",
            self.level_name,
            after.current,
            if died { ", DEAD" } else { "" },
        );
        if died {
            // У огня нет владельца: EntityDamagerImp обнуляет атакующего (`sub_584A50`:
            // `[edi+0x30] = 0`), значит подвиг не кому кредитовать. Flame и не рвёт тело.
            self.retire_dead_body(walker, false, None);
        }
    }

    /// M10: every grid cell `placement` occupies right now — its own hex plus
    /// [`PopulationPlacement::footprint_rings`] rings around it
    /// ([`crate::logic::hex::footprint`]), resolved to `grid` indices with off-grid cells dropped.
    ///
    /// One cell for a person and for a `tiny` vehicle, seven for a `small` one, nineteen for
    /// `huge`/`large` — `sub_55B580`'s own shape. Kept as an associated function rather than a
    /// method on [`PopulationPlacement`] because it needs the grid to turn `(x, y)` back into an
    /// index, and a placement deliberately carries no grid reference.
    pub(in crate::level::scene) fn footprint_hexes(
        grid: &Grid,
        placement: &PopulationPlacement,
    ) -> Vec<usize> {
        let Some((x, y)) = grid.coords(placement.hex) else {
            return Vec::new();
        };
        if placement.footprint_rings == 0 {
            // The overwhelmingly common case (every person on every map): skip the allocation the
            // general path needs and hand back the hex this placement already knows.
            return vec![placement.hex];
        }
        hex::footprint(x, y, placement.footprint_rings)
            .into_iter()
            .filter_map(|(cx, cy)| grid.index(cx, cy))
            .collect()
    }

    /// (прогоны 09.09: «трамвай проехал мимо Джоба», затем вечер-5: «джип вообще не
    /// мог никуда поехать — unreachable») — занятость, которой поле проходимости меряет путь
    /// ТЕХНИКИ.
    ///
    /// Оригинал: предикат перехода
    /// `sub_55AD30` проверяет не ПЛОЩАДЬ габарита, а ПОЛОСУ по направлению хода — `sub_55C860`
    /// (три клетки: соседи исходной в `dir-1`/`dir`/`dir+1`, small) или `sub_55C8F0` (пять
    /// клеток 12-розы — поперечный веер на 1–2 клетки вперёд, large/huge), и хвост `sub_55C3F0`
    /// **выпускает враждебные ходоку-игроку тела из проверки вовсе** («давить врагов»). Прежняя
    /// дилатация площадью footprint'а была жёстче оригинала вдвое-вчетверо и запирала машину на
    /// людной улице («unreachable» в car1.log). Здесь остаётся:
    /// 1. одинарная занятость + вычищенный СОБСТВЕННЫЙ габарит (волна обязана выйти из центра);
    /// 2. враждебные тела НЕ занимают клетки ТЕХНИКЕ стороны игрока — путь идёт сквозь, а смерть
    ///    при проезде кладёт [`Self::crush_enemies_under`]. Правило КОРПУСНОЕ и гейтится
    ///    габаритом: ходок без `footprint_rings` (пеший поток `sub_55A080`/`sub_55AC80`) занятые
    ///    клетки блокирует ВСЕГДА, в том числе враждебные;
    /// 3. полоса — ПОСТФИЛЬТР пути ([`Self::cut_path_at_swept_blockade`]): обрезка на первом
    ///    переходе с занятой не-врагом полосой, «доехал и встал».
    pub(in crate::level::scene) fn walker_occupancy(
        &self,
        walker: usize,
        placement: &PopulationPlacement,
    ) -> Vec<Option<u32>> {
        let mut occupancy = self.occupancy_by_hex();
        if let Some(sealed) = self.sealed_grid.as_ref() {
            for hex in Self::footprint_hexes(sealed, placement) {
                if let Some(slot) = occupancy.get_mut(hex) {
                    *slot = None;
                }
            }
        }
        // «Давить врагов» — правило КОРПУСА ТЕХНИКИ, а не пешего потока: освобождение
        // враждебных клеток живёт в хвосте `sub_55C3F0` внутри предиката волны ТЕХНИКИ
        // (`sub_55AD30`: сторона ходока == 4 && оккупант враг по группам `sub_576A80` → клетка
        // ПРОХОДИМА). Пеший поток (`sub_55A080`/`sub_55AC80`) занятые клетки блокирует ВСЕГДА,
        // враждебные в том числе — поэтому гейт по габариту: `footprint_rings > 0` (техника).
        // Без гейта игрок-пешеход проходил сквозь тела NPC (регрессия 81cacdbc/KDR-144: хвост
        // распространили на всех ходоков). Свои и нейтралы остаются препятствием — как у
        // оригинала.
        let walker_is_player_side = placement.footprint_rings > 0
            && self
                .entities
                .entry(walker)
                .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
        if walker_is_player_side {
            for slot in occupancy.iter_mut() {
                if let Some(occupant) = *slot {
                    let occupant = occupant as usize;
                    if self.hostile_between(walker, occupant) {
                        *slot = None;
                    }
                }
            }
        }
        occupancy
    }

    /// `PathShowDrv`'s own vector: the hexes of the CURRENT walk that are still ahead of the
    /// walking body, i.e. exactly what hex overlay layer 0 (`path_grid`) shows.
    ///
    /// Empty whenever nobody is walking, or the walk that is running carries no `PathShowDrv`
    /// ([`ActiveMovement::path_shown`] -- the AI's own flag words do not set
    /// [`activity::DRV_PATH_SHOW`]).
    ///
    /// **How the shortening lines up.** The original keeps the route in `PathCalcer`'s own order,
    /// target → unit, and its slot 2 (`sub_5C0300`) drops the LAST element on every step taken
    /// ([ДИЗ] `this[12] -= 8` @ `0x5C0313`, then refill `0x5C032D` + switch on `0x5C033D`) — i.e.
    /// the element nearest the body. This port stores the route the other way round
    /// ([`crate::logic::path::PassField::path_to`] hands back MOVEMENT order, `start` excluded), so
    /// the same set is `path[hexes_traveled..]` and no element has to be moved at all: the layer
    /// simply reads shorter as the counter climbs. The first hex disappears the moment the body
    /// crosses its centre ([`crate::logic::movement::MovingBody::hexes_traveled`]).
    ///
    /// ⚠️ Deliberately NOT truncated to what the body can afford
    /// ([`crate::logic::movement::MovingBody::affordable_hexes`]): the original hands `PathShowDrv`
    /// the whole route the order was given, and the mover stopping early is `StepLimitDrv`'s
    /// business, not the highlight's.
    #[must_use]
    pub(in crate::level::scene) fn moving_route_hexes(&self) -> Vec<usize> {
        // п.2-бис: маршруты ВСЕХ идущих ходьб со включённым `PathShowDrv` — слой 0
        // оригинала держит по муверу на сущность, у каждой показанной ходьбы свой декоратор.
        let mut all = Vec::new();
        for active in &self.active_movements {
            if !active.path_shown {
                continue;
            }
            let walked = usize::try_from(active.body.hexes_traveled()).unwrap_or(usize::MAX);
            if let Some(rest) = active.body.path().get(walked..) {
                all.extend_from_slice(rest);
            }
        }
        all
    }

    /// Every crossing-point hex on `grid` -- the grid-only half of [`AnchoredOverlay::joint`],
    /// pulled out so both branches of [`Self::grid_overlay_layers`] (anchored and anchor-less) can
    /// build it the same way.
    #[must_use]
    pub(in crate::level::scene) fn joint_hexes(grid: &Grid) -> Vec<[f32; 3]> {
        let crossings = CrossingPoints::from_grid(grid);
        crossings
            .numbers()
            .flat_map(|number| crossings.hexes(number).iter().copied())
            .map(|index| grid.hexes[index].center)
            .collect()
    }

    /// The live occupancy of the running map, as the seating loop of a scripted spawn wants it —
    /// [`Self::occupancy_by_hex`] (every cell a body stands on right now, footprints included)
    /// turned into the [`Occupancy`] set `crate::logic::spawn_runtime` threads through its callers.
    ///
    /// Not a fresh, all-free set: `PoL::SpawnAct` runs against the level's OWN entity registry
    /// (`recon-script-09` §4, §9), so a body spawned by a script cannot sit down where somebody is
    /// already standing.
    pub(in crate::level::scene) fn live_occupancy(&self, grid: &Grid) -> Occupancy {
        let mut occupied = Occupancy::new(grid.hexes.len());
        for (hex, holder) in self.occupancy_by_hex().into_iter().enumerate() {
            if holder.is_some() {
                occupied.claim(hex);
            }
        }
        occupied
    }
}
