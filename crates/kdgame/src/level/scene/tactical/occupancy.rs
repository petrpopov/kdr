//! Тактика: занятость клеток, следы тел, раздавливание, огонь на клетках.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

impl GameScene {
    /// Занятость гексов — см. [`World::occupancy_by_hex`].
    #[must_use]
    pub(in crate::level::scene) fn occupancy_by_hex(&self) -> Vec<Option<u32>> {
        self.world.occupancy_by_hex()
    }

    /// Занятость для волны, которую ведёт ИИ-тело `mover`: клетки, занятые им САМИМ, свободны. Тест прохода `{ДИЗ sub_55AC80}` блокирует клетку, только когда её оккупант не ходящий (`v9 != *(this + 1)`), — весь габарит, а не одна стартовая клетка: паук (`small`, семь клеток) иначе не выходил из центра своего корпуса, и каждый выбор точки ИИ отвечал «мне некуда ходить».
    /// У хода игрока то же делает [`Self::walker_occupancy`] (с правилом «давить врагов», которое ИИ-сторону не касается).
    pub(in crate::level::scene) fn occupancy_for_mover(&self, mover: usize) -> Vec<Option<u32>> {
        let mut occupancy = self.occupancy_by_hex();
        if let Ok(own) = u32::try_from(mover) {
            for slot in &mut occupancy {
                if *slot == Some(own) {
                    *slot = None;
                }
            }
        }
        occupancy
    }

    /// Клетки ПОЛОСЫ корпуса для перехода `from →dir` (без проверки занятости) — геометрия `sub_55C860`/`sub_55C8F0`; [`Self::cut_path_at_swept_blockade`] применяет её к пути.
    pub(in crate::level::scene) fn hull_strip_hexes(
        &self,
        walker: usize,
        from: usize,
        dir: usize,
    ) -> Vec<usize> {
        let Some(grid) = self.world.sealed_grid.as_ref() else {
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

    /// «Доехал и встал»: ПОЛОСА корпуса — постфильтр пути ≙ предикат `sub_55AD30`. Переход `from →dir` запрещён, когда хоть одна клетка полосы занята телом, НЕ враждебным ходоку-игроку. Полоса — таблицы самого образа (`dword_703FB0/703FB4`, `dword_704010/704014/704018/70401C`, снятые с копии kdgame.exe):
    /// - `small` (`footprint_rings == 1` → `sub_55C860`): три клетки — соседи исходной в `dir-1`, `dir`, `dir+1` (6-роза);
    /// - `large`/`huge` (`rings == 2` → `sub_55C8F0`): пять клеток 12-розы — поперечный веер на 1–2 клетки вперёд: индексы `2dir-2`, `2dir-1`, `2dir`, `2dir+2` и «дальняя» (`704018/70401C`) при `2dir`;
    /// - `tiny`/пешеход (`rings == 0`): только клетка входа — её уже проверила волна.
    ///   Путь обрезается ДО первого запрещённого перехода: машина «доехала и встала» перед препятствием. ОТСТУПЛЕНИЕ: волна о полосе не знает (её предикат не видит направления), постфильтр режет вместо объезда.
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
        let Some(grid) = self.world.sealed_grid.as_ref() else {
            return path;
        };
        let occupancy = self.occupancy_by_hex();
        let walker_is_player_side = self
            .world
            .entities
            .entry(walker)
            .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
        // Клетка полосы свободна: пуста, занята самим ходоком или (ходок — игрок) враждебным телом («давить врагов», хвост `sub_55C3F0`).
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
                    self.level.name
                );
                return path[..step].to_vec();
            }
            from = next;
        }
        path
    }

    /// «Давить врагов» ≙ `PassDrv` (`sub_5BF570`, vtable `0x698028`): звено Driver-цепочки MoveActivity, на ходу проверяющее клетки СТОПЫ корпуса. Правила оригинала: оккупант-техника — СТОП (не давится); самодвижущаяся машина (робот, `[VehicleInfo+0x34]==1`, `sub_517300`) не давит вовсе; машина игрока давит только врагов (`sub_576A80`; нейтралы — СТОП); гибель — `sub_518BC0(жертва, МАШИНА)` `{ДИЗ 0x5BF715..0x5BF71F}`: гарантированное выбытие БЕЗ урона, ОЗ не читаются. Отвечает `true`, когда движение должно ОСТАНОВИТЬСЯ. Порт зовёт это на каждой ВОШЕДШЕЙ клетке по всем клеткам габарита новой позиции; пеший и `tiny`-робот сюда не попадают (`footprint_rings == 0`).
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
        let Some(grid) = self.world.grid.clone() else {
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
            // Техника не давится ВООБЩЕ — стоп, какая бы сторона ни была.
            if self
                .try_body(victim)
                .is_some_and(|victim| victim.section == Section::Vehicles)
            {
                halt = true;
                continue;
            }
            if !self.hostile_between(walker, victim) {
                // Мирный/свой под стопой не давится, машина останавливается.
                halt = true;
                continue;
            }
            eprintln!(
                "kdr level {}: body #{walker} runs over hostile #{victim} around hex \
                 {centre_hex} -- crushed, guaranteed (PassDrv sub_5BF570)",
                self.level.name
            );
            self.retire_dead_body(victim, true, Some(walker));
        }
        halt
    }

    /// ≙ тик опасной зоны `PassDrv` (слот 3 `sub_5BF2B0`): на каждом ВОШЕДШЕМ шаге маршрута. Тело смотрит клетку под собой (`cell+0x2C` ≙ [`EffectManager::fire_amount_at`](crate::level::effects::EffectManager::fire_amount_at)); если клетка горит и слово активности несло бит «разрешение урона зоны» ([`activity::DRV_ZONE_DAMAGE`], бит 4 флаг-слова `PassDrv`, [`ActiveMovement::zone_damage`]), счётчик `strategy[+88]` ([`PopulationPlacement::fire_steps`]) растёт, и КАЖДЫЙ ПЯТЫЙ шаг наносит урон `amount` (RiskSiteImp+4 — сумма flame-пары взрыва-поджигателя) типом 6 = flame ({ДИЗ} `sub_584A50`: величина из слота 1 источника `sub_516700` = `fld [ecx+4]`, тип захардкожен) по существующему damage-пути: резист flame из `people.txt` ([`damage::route`]), flame НЕ входит в порог разрыва тела.
    /// Здесь урон ТОЛЬКО за шаги (ветки стояния в `sub_5BF2B0` нет); стоящее в огне тело горит в начале своего хода — шаг 6 `sub_530710` ([`Self::begin_side_turn`]). Счётчик живёт на теле, не на маршруте: 5 шагов по огню двумя прогулками дают тот же один урон, что одна пятишаговая.
    pub(in crate::level::scene) fn scorch_walker_on_fire(
        &mut self,
        walker: usize,
        hex: usize,
        zone_damage: bool,
        danger_armed: &mut bool,
    ) {
        let Some(amount) = self.audio.effects.fire_amount_at(hex) else {
            // Ветка `else` `sub_5BF2B0`: шаг по негорящей клетке взводит бит 8 (строка «опасная зона» ждёт пятого горящего шага).
            *danger_armed = true;
            return;
        };
        if !zone_damage {
            return;
        }
        let Some(placement) = self.try_body_mut(walker) else {
            return;
        };
        let Some(health) = placement.health else {
            return;
        };
        placement.fire_steps = placement.fire_steps.wrapping_add(1);
        let steps_on_fire = placement.fire_steps;
        let resistances = placement.resistances;
        let name = if placement.display_name.trim().is_empty() {
            placement.sys_name.clone()
        } else {
            placement.display_name.clone()
        };
        // Счёт шагов виден в логе: урон только на каждом пятом, и без этой строки «прошёл по огню без урона» не отличить от «шагов по огню было меньше пяти».
        eprintln!(
            "kdr level {}: body #{walker} stepped on burning hex {hex} -- fire step {steps_on_fire} (damage every 5th), fire {amount}",
            self.level.name
        );
        if steps_on_fire % 5 != 0 {
            return;
        }
        // `sub_5BF2B0`: перед уроном, если бит 8 взведён, в ленту идёт `act_danger_zone` («%s: опасная зона!») с именем ходока.
        if *danger_armed {
            let line =
                crate::data::str_res::format1(self.level.strings.get("act_danger_zone"), &name);
            self.post_message(line);
        }
        // Flame доходит до пула здоровья после сопротивления; другого исхода у вида `flame` в `damage::route` нет.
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
        // Раны — в живые каналы (`sub_526BE0` рядом с `sub_526B50`).
        let fire_steps = placement.fire_steps;
        self.wound_channels_after_health_change(walker, after.current - before, after);
        // Бит `8` флагов `0x2F`: событие `5` шины с нулевым атакующим — гражданский, обжёгшийся на шаге, пугается и бежит ([`Self::note_civilian_hit_without_attacker`]).
        self.note_civilian_hit_without_attacker(walker);
        // Флаги удара `0x2F` (`push 0x2f` у `0x5BF4E6`): бит 4 — строка ленты `aiu_entity_damaged` ({ДИЗ} `sub_584D60` → `sub_5299B0`).
        if points > 0 {
            self.announce_damage_pairs(walker, &[(points, crate::logic::items::DamageType::Flame)]);
        }
        eprintln!(
            "kdr level {}: body #{walker} crossed burning hex {hex} -- fire step {fire_steps}, \
             {points} flame damage, hp {before} -> {}{}",
            self.level.name,
            after.current,
            if died { ", DEAD" } else { "" },
        );
        if died {
            // У огня нет владельца: EntityDamagerImp обнуляет атакующего (`sub_584A50`: `[edi+0x30] = 0`), некому кредитовать подвиг. Flame и не рвёт тело.
            self.retire_dead_body(walker, false, None);
        }
    }

    /// Каждая клетка сетки, которую `placement` занимает сейчас: свой гекс плюс [`PopulationPlacement::footprint_rings`] колец вокруг ([`crate::logic::hex::footprint`]), в индексах `grid` без клеток вне сетки. Одна клетка у человека и `tiny`-машины, семь у `small`, девятнадцать у `huge`/`large` — форма `sub_55B580`. Ассоциированная функция, а не метод [`PopulationPlacement`]: нужна сетка, чтобы вернуть `(x, y)` в индекс, а размещение сетки не ссылает.
    pub(in crate::level::scene) fn footprint_hexes(
        grid: &Grid,
        placement: &PopulationPlacement,
    ) -> Vec<usize> {
        let Some((x, y)) = grid.coords(placement.hex) else {
            return Vec::new();
        };
        if placement.footprint_rings == 0 {
            // Подавляющий случай (каждый человек на каждой карте): пропускаем аллокацию общего пути и отдаём гекс, который размещение уже знает.
            return vec![placement.hex];
        }
        hex::footprint(x, y, placement.footprint_rings)
            .into_iter()
            .filter_map(|(cx, cy)| grid.index(cx, cy))
            .collect()
    }

    /// Занятость, которой поле проходимости меряет путь ТЕХНИКИ («трамвай проехал мимо Джоба»; «джип вообще не мог никуда поехать — unreachable»). Оригинал: предикат перехода `sub_55AD30` проверяет не ПЛОЩАДЬ габарита, а ПОЛОСУ по направлению хода — `sub_55C860` (три клетки, small) или `sub_55C8F0` (пять клеток 12-розы, large/huge), и хвост `sub_55C3F0` ВЫПУСКАЕТ враждебные ходоку-игроку тела из проверки («давить врагов»). Прежняя дилатация площадью footprint была жёстче оригинала вдвое-вчетверо и запирала машину на людной улице. Остаётся:
    /// 1. одинарная занятость + вычищенный СОБСТВЕННЫЙ габарит (волна обязана выйти из центра);
    /// 2. враждебные тела НЕ занимают клетки ТЕХНИКЕ стороны игрока — путь идёт сквозь, смерть при проезде кладёт [`Self::crush_enemies_under`]. Правило КОРПУСНОЕ и гейтится габаритом: ходок без `footprint_rings` (пеший поток `sub_55A080`/`sub_55AC80`) занятые клетки блокирует ВСЕГДА, враждебные тоже;
    /// 3. полоса — ПОСТФИЛЬТР пути ([`Self::cut_path_at_swept_blockade`]): обрезка на первом переходе с занятой не-врагом полосой, «доехал и встал».
    pub(in crate::level::scene) fn walker_occupancy(
        &self,
        walker: usize,
        placement: &PopulationPlacement,
    ) -> Vec<Option<u32>> {
        let mut occupancy = self.occupancy_by_hex();
        if let Some(sealed) = self.world.sealed_grid.as_ref() {
            for hex in Self::footprint_hexes(sealed, placement) {
                if let Some(slot) = occupancy.get_mut(hex) {
                    *slot = None;
                }
            }
        }
        // «Давить врагов» — правило КОРПУСА ТЕХНИКИ, а не пешего потока: освобождение враждебных клеток живёт в хвосте `sub_55C3F0` внутри предиката волны ТЕХНИКИ (`sub_55AD30`: сторона ходока == 4 && оккупант враг по группам `sub_576A80` → клетка ПРОХОДИМА). Пеший поток (`sub_55A080`/`sub_55AC80`) занятые клетки блокирует ВСЕГДА, враждебные тоже — поэтому гейт по габариту `footprint_rings > 0` (техника). Без гейта игрок-пешеход проходил сквозь тела NPC (хвост распространили на всех ходоков). Свои и нейтралы остаются препятствием, как у оригинала.
        let walker_is_player_side = placement.footprint_rings > 0
            && self
                .world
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

    /// Собственный вектор `PathShowDrv`: гексы ТЕКУЩЕЙ ходьбы, ещё лежащие впереди тела, — ровно то, что показывает слой 0 оверлея (`path_grid`). Пусто, когда никто не идёт или идущая ходьба не несёт `PathShowDrv` ([`ActiveMovement::path_shown`]: флаг-слова ИИ не ставят [`activity::DRV_PATH_SHOW`]).
    /// Сокращение: оригинал хранит маршрут в порядке `PathCalcer` — цель → юнит, и его слот 2 (`sub_5C0300`) сбрасывает ПОСЛЕДНИЙ элемент на каждом шаге ({ДИЗ} `this[12] -= 8` @ `0x5C0313`, затем перезаполнение `0x5C032D` + switch на `0x5C033D`), то есть ближайший к телу. Порт хранит маршрут наоборот ([`crate::logic::path::PassField::path_to`] — порядок движения, `start` исключён), поэтому то же множество — `path[hexes_traveled..]`, и ничего двигать не надо: слой просто читается короче по мере роста счётчика. Первый гекс исчезает, как только тело пересекает его центр ([`crate::logic::movement::MovingBody::hexes_traveled`]).
    /// ⚠️ Нарочно НЕ обрезается по тому, что тело может себе позволить ([`crate::logic::movement::MovingBody::affordable_hexes`]): оригинал отдаёт `PathShowDrv` весь маршрут приказа, а ранняя остановка мувера — дело `StepLimitDrv`, не подсветки.
    #[must_use]
    pub(in crate::level::scene) fn moving_route_hexes(&self) -> Vec<usize> {
        // Маршруты ВСЕХ идущих ходьб со включённым `PathShowDrv`: слой 0 оригинала держит по муверу на сущность, у каждой показанной ходьбы свой декоратор.
        let mut all = Vec::new();
        for active in &self.movement.active {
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

    /// Гексы ОТКРЫТЫХ точек перехода на `grid` — графовая половина [`AnchoredOverlay::joint`], вынесенная, чтобы обе ветки [`Self::grid_overlay_layers`] (с якорем и без) строили её одинаково. `open` — [`Self::open_exit_slots`]: `sub_526E50` собирает слой из слотов, на которые отвечает «да» слот 9 `dword_70FD74` (тест `sub_5498A0`), закрытые зоны не горят.
    #[must_use]
    pub(in crate::level::scene) fn joint_hexes(grid: &Grid, open: &[u8]) -> Vec<[f32; 3]> {
        let crossings = CrossingPoints::from_grid(grid);
        crossings
            .numbers()
            .filter(|number| open.contains(number))
            .flat_map(|number| crossings.hexes(number).iter().copied())
            .map(|index| grid.hexes[index].center)
            .collect()
    }

    /// Живая занятость идущей карты в виде, который нужен посадочному циклу скриптового спавна: [`Self::occupancy_by_hex`] (каждая клетка, на которой тело стоит сейчас, габариты включая) в [`Occupancy`], которую `crate::logic::spawn_runtime` протаскивает через вызывающих. Не свежий пустой набор: `PoL::SpawnAct` работает с СОБСТВЕННЫМ реестром сущностей уровня (`recon-script-09` §4, §9), поэтому тело, рождённое скриптом, не может сесть туда, где уже кто-то стоит.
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
