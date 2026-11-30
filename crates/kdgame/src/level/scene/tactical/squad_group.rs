//! Тактика: YOLO «группа отряда» (`port.yolo.squad_group`): выделение нескольких бойцов, групповой приказ идти, групповые стойки.
//!
//! {ВЫВ решение порта} У оригинала игрок выделяет одно тело (`GameForm+0x30`); групповая ходьба `PoL::MultiMoveActivity` (`sub_5ADBC0`) есть только у скриптов. Функция живёт за галкой и общим YOLO; выключено — ни одна клавиша сюда не ведёт.

use crate::level::scene::input::HotKey;
use crate::level::scene::*;
use crate::logic::group_cells;

/// Как ходоку группы шагнуть в этом кадре ([`GameScene::group_step_gate`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum GroupStep {
    /// Обычный шаг.
    Free,
    /// Шаг не дальше центра гекса, к которому идёт: гекс после него держит товарищ.
    ToCentre,
    /// Стоять: гекс, к которому идёт, держит идущий товарищ.
    Wait,
    /// Встать совсем ([`GameScene::stop_group_walker_before_mate`]): путь впереди держит стоящий товарищ.
    Stop,
}

/// Кто держит гекс на пути ходока группы ([`GameScene::group_hex_holder`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum GroupHold {
    /// Идущий товарищ: освободит, ожидание (и страховка) разводит.
    Walking,
    /// Стоящий товарищ (без ходьбы): не уйдёт, ходок встаёт перед ним.
    Standing,
}

/// Приказ члену группы: клетка и путь к ней (порядком движения, без клетки старта).
pub(in crate::level::scene) type GroupRoute = (usize, Vec<usize>);

/// Итог одного круга раздачи ([`GameScene::plan_group_round`]).
struct GroupRound {
    /// Приказ каждому члену группы (порядком `world.group`); `None` — стоит.
    orders: Vec<Option<GroupRoute>>,
    /// Члены группы, ставшие стоящими в этом круге (пусто — раздача окончательная).
    newly: Vec<usize>,
    /// Клетка, которую раздача дала идущему (до мест остановки); стоящим — `None`.
    assigned: Vec<Option<usize>>,
}

impl GameScene {
    /// Включена ли функция (общий YOLO и своя галка).
    #[must_use]
    pub(in crate::level::scene) fn squad_group_on(&self) -> bool {
        yolo_on(crate::core::config::YOLO_SQUAD_GROUP_KEY)
    }

    /// Люди отряда, которых можно взять в группу: порядок панели, без сидящих в носителе.
    fn group_candidates(&self) -> Vec<usize> {
        self.squad_panel_order()
            .into_iter()
            .filter(|&body| self.carrier_of(body).is_none())
            .collect()
    }

    /// Поставить группу `bodies` (берутся только кандидаты, порядком панели): два и больше — группа, `selected` снят; один — обычный выбор; ноль — ничего не меняется. Лента: «Выделено бойцов: N».
    /// ⚠️ Группа пишется ПОСЛЕ снятия выбора и не через [`Self::select`]: тот снимает группу.
    pub(in crate::level::scene) fn set_squad_group(&mut self, bodies: &[usize]) {
        let group: Vec<usize> = self
            .group_candidates()
            .into_iter()
            .filter(|body| bodies.contains(body))
            .collect();
        match group.len() {
            0 => {}
            1 => {
                self.select(group[0]);
                self.announce_selection(group[0]);
            }
            count => {
                self.world.selected = None;
                self.world.group = group;
                self.post_message(format!("Выделено бойцов: {count}"));
                eprintln!(
                    "kdrport level {}: squad group = {:?} (YOLO squad_group)",
                    self.level.name, self.world.group
                );
            }
        }
    }

    /// Ctrl/Cmd+A: весь отряд.
    pub(in crate::level::scene) fn select_whole_squad(&mut self) {
        if !self.squad_group_on() || self.selection_input_locked() {
            return;
        }
        let all = self.group_candidates();
        self.set_squad_group(&all);
    }

    /// Shift+цифра: боец слота `slot` (с 1) входит в группу (или выходит, если уже в ней); при одиночном выборе группа = {выбранный, боец}; ни группы, ни выбора — обычный выбор слота.
    pub(in crate::level::scene) fn toggle_squad_slot_in_group(&mut self, slot: usize) {
        let Some(body) = self.squad_member_index(slot) else {
            return;
        };
        if !self.toggle_body_in_group(body) {
            self.select_squad_slot(slot);
        }
    }

    /// {ВЫВ решение порта} Shift+щелчок по телу своего бойца на карте или по его аватарке — то же, что Shift+цифра его слота ([`Self::toggle_body_in_group`]); ни группы, ни выбора — обычный выбор щелчком ([`Self::try_select_by_player`]). `false` — Shift не зажат, опция выключена или `body` в группу не берётся (не человек отряда, сидит в носителе): щелчок идёт своим обычным путём.
    pub(in crate::level::scene) fn shift_click_squad_body(&mut self, body: usize) -> bool {
        if !self.shift_picks_group_member(body) {
            return false;
        }
        if !self.toggle_body_in_group(body) {
            self.try_select_by_player(body);
        }
        true
    }

    /// Разбирает ли Shift над телом `body` группа (а не поворот оригинала): опция включена, Shift зажат, `body` — кандидат группы ([`Self::group_candidates`]: человек отряда не в носителе).
    #[must_use]
    pub(in crate::level::scene) fn shift_picks_group_member(&self, body: usize) -> bool {
        self.input.held_keys.shift
            && self.squad_group_on()
            && self.group_candidates().contains(&body)
    }

    /// Боец `body` входит в группу (или выходит, если уже в ней); при одиночном выборе группа = {выбранный, боец}; остался один — обычный выбор. `false` — ни группы, ни выбора: вызывающий выбирает бойца обычным путём (своим для цифры и для щелчка).
    fn toggle_body_in_group(&mut self, body: usize) -> bool {
        let mut wanted: Vec<usize> = if self.world.group.is_empty() {
            self.world.selected.into_iter().collect()
        } else {
            self.world.group.clone()
        };
        if let Some(at) = wanted.iter().position(|&member| member == body) {
            wanted.remove(at);
        } else {
            wanted.push(body);
        }
        if wanted.is_empty() {
            return true;
        }
        if wanted.len() == 1 && self.world.group.is_empty() {
            return false;
        }
        self.set_squad_group(&wanted);
        true
    }

    /// Раз в кадр: выбывшие (погибли, ушли с карты, сели в носитель, перестали быть отрядом) уходят из группы; остался один — обычный выбор; сценарий ведёт игру или опция выключена — группа снимается.
    pub(in crate::level::scene) fn prune_squad_group(&mut self) {
        if self.world.group.is_empty() {
            return;
        }
        // Опцию выключили, пока группа выделена, или сценарий ведёт игру — группа снимается.
        if self.script_leads_the_game() || !self.squad_group_on() {
            self.world.group.clear();
            return;
        }
        let alive = self.group_candidates();
        self.world.group.retain(|body| alive.contains(body));
        if self.world.group.len() == 1 {
            let last = self.world.group.remove(0);
            self.select(last);
        }
    }

    /// Идёт ли групповой приказ: кто-то из его ходоков ещё в пути.
    #[must_use]
    pub(in crate::level::scene) fn group_walk_in_flight(&self) -> bool {
        self.movement
            .active
            .iter()
            .any(|active| self.movement.group_walkers.contains(&active.index))
    }

    /// Заперт ли групповой приказ: как одиночный ([`Self::player_input_locked`]); второй приказ посреди групповой ходьбы не принимается (подмена приказа на ходу строит путь от клетки старта и берёт плату второй раз — doc [`Self::start_move_to_cursor`]).
    #[must_use]
    pub(in crate::level::scene) fn group_order_locked(&self) -> bool {
        self.player_input_locked()
    }

    /// Запас клеток члена группы на этот приказ: `None` — он не пойдёт (выбыл, оглушён извлечением импланта, нет снимка движения или скорости, запас `0` — гейт первого шага); вне боя запас не ограничен (очки не списываются, `mp_accounting_enabled`).
    fn group_member_reach(&mut self, body: usize) -> Option<usize> {
        if self.is_gone(body) || self.implant_immobilized(body) {
            return None;
        }
        let budget = self.walk_budget_hexes(body);
        if budget == 0 || self.try_body(body)?.move_speed().is_none() {
            return None;
        }
        Some(if self.world.combat.current {
            usize::try_from(budget).unwrap_or(usize::MAX)
        } else {
            usize::MAX
        })
    }

    /// Куда послать каждого члена группы (порядком `world.group`) при приказе к `target`; `None` — стоит. {ВЫВ решение порта}: место, где боец РЕАЛЬНО встанет, у всех разное и не совпадает с клеткой стоящего:
    /// * стоящие (нет запаса, [`Self::group_member_reach`]) держат свою клетку — её не раздают;
    /// * конечные клетки раздаёт [`group_cells::assign_group_cells`] (по пути от точки, занятые чужими и стоящими не выдаются, клетки идущих членов группы свободны; точка — ближнему по пути, остальным — кучка вокруг неё с наименьшей суммой путей, чтобы пути не перекрещивались); не получивший клетки — тоже стоящий;
    /// * путь — [`Self::group_member_route`]: сквозь стоящих никогда; нет обхода — только до клетки перед первым стоящим;
    /// * в бою боец встаёт там, где кончится запас: если это место занято (конечная другого, место остановки уже разобранного, клетка стоящего), он идёт к ближайшей свободной клетке назад по своему пути ([`group_cells::retreat_target`]) — такой путь не длиннее запаса, поэтому в «недошедшие» он не попадает; свободной нет — стоит. Так же выбирается место остановки на пути, укороченном перед стоящим (и вне боя).
    ///
    /// Каждый новый стоящий не освобождает свою клетку, а держит её — раздача повторяется, пока множество стоящих растёт.
    #[cfg(test)]
    pub(in crate::level::scene) fn plan_group_orders_to(
        &mut self,
        target: usize,
    ) -> Vec<Option<usize>> {
        self.plan_group_routes_to(target)
            .into_iter()
            .map(|order| order.map(|(cell, _)| cell))
            .collect()
    }

    /// [`Self::plan_group_orders_to`] вместе с путём каждого: `(клетка приказа, путь к ней)` — путь порядком движения, без клетки старта; им боец и пойдёт ([`Self::order_player_move_on_route`]).
    pub(in crate::level::scene) fn plan_group_routes_to(
        &mut self,
        target: usize,
    ) -> Vec<Option<GroupRoute>> {
        self.plan_group_to(target).orders
    }

    /// Клетки, которые [`Self::plan_group_routes_to`] раздал членам группы (до мест остановки): куда боец шёл бы, будь путь свободен. Тестам — чтобы ставить товарища на путь, не завися от выбора пути.
    #[cfg(test)]
    pub(in crate::level::scene) fn plan_group_cells_to(
        &mut self,
        target: usize,
    ) -> Vec<Option<usize>> {
        self.plan_group_to(target).assigned
    }

    /// Раздача [`Self::plan_group_routes_to`]: круги [`Self::plan_group_round`], пока множество стоящих растёт.
    fn plan_group_to(&mut self, target: usize) -> GroupRound {
        let members = self.world.group.clone();
        let reach: Vec<Option<usize>> = members
            .iter()
            .map(|&body| self.group_member_reach(body))
            .collect();
        let mut standing: Vec<bool> = reach.iter().map(Option::is_none).collect();
        loop {
            let round = self.plan_group_round(target, &members, &reach, &standing);
            if round.newly.is_empty() {
                return round;
            }
            for &member in &round.newly {
                standing[member] = true;
            }
        }
    }

    /// Один круг [`Self::plan_group_orders_to`] при известных стоящих: клетки идущим и места их остановки ([`GroupRound`]).
    fn plan_group_round(
        &self,
        target: usize,
        members: &[usize],
        reach: &[Option<usize>],
        standing: &[bool],
    ) -> GroupRound {
        let mut round = GroupRound {
            orders: vec![None; members.len()],
            newly: Vec::new(),
            assigned: vec![None; members.len()],
        };
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return round;
        };
        let member_of = |owner: Option<u32>| {
            owner.and_then(|owner| {
                let owner = usize::try_from(owner).ok()?;
                members.iter().position(|&body| body == owner)
            })
        };
        // Занятость всеведущая; клетки идущих членов группы свободны, стоящие свою держат.
        let mut occupancy = self.occupancy_by_hex();
        for slot in occupancy.iter_mut() {
            if member_of(*slot).is_some_and(|member| !standing[member]) {
                *slot = None;
            }
        }
        let from_target = PassField::compute(sealed, target, occupant_lookup(&occupancy));
        let occupied = |hex: usize| occupancy.get(hex).copied().flatten().is_some();
        let mut ranked = group_cells::ranked_cells(&from_target, occupied);
        let joint = |hex: usize| {
            sealed
                .hexes
                .get(hex)
                .and_then(|cell| sealed.property_of(cell))
                .map_or(0, |property| property.joint)
        };
        let exit = self
            .open_exit_slots()
            .into_iter()
            .map(|slot| 1u32 << (slot - 1))
            .find(|bit| joint(target) & bit != 0);
        let outside_exit = |hex| exit.is_some_and(|bit| joint(hex) & bit == 0);
        let distance = |hex| {
            from_target
                .distance(hex)
                .unwrap_or_else(|| u32::try_from(sealed.hexes.len()).unwrap_or(u32::MAX))
        };
        if let Some(bit) = exit {
            // Дорисованный участок может огибать соседнюю зону. Волна из
            // точки не обязана видеть всякую клетку, до которой дойдёт боец.
            let known: BTreeSet<_> = ranked.iter().copied().collect();
            ranked.extend((0..sealed.hexes.len()).filter(|&hex| {
                joint(hex) & bit != 0
                    && !occupied(hex)
                    && !known.contains(&hex)
                    && !hex::hex_is_solid(&sealed.hexes[hex])
            }));
            ranked.sort_unstable_by_key(|&hex| (outside_exit(hex), distance(hex), hex));
        }
        let movers: Vec<usize> = (0..members.len()).filter(|&m| !standing[m]).collect();
        // Достижимость — волной каждого бойца от его клетки, сквозь своих (тем же правилом, что путь [`Self::player_route_ignoring`]).
        let fields: Vec<Option<PassField>> = movers
            .iter()
            .map(|&member| {
                let body = members[member];
                let placement = self.try_body(body)?;
                let mut own = self.walker_occupancy(body, placement);
                for slot in own.iter_mut() {
                    if member_of(*slot).is_some() {
                        *slot = None;
                    }
                }
                Some(self.walker_pass_field(body, sealed, placement.hex, &own))
            })
            .collect();
        // Выгоднее занять ещё одну красную клетку, чем сократить все маршруты.
        // Штраф передаём и в жадный решатель для групп свыше 13 бойцов.
        let penalty =
            u32::try_from(sealed.hexes.len().saturating_mul(movers.len() + 1)).unwrap_or(u32::MAX);
        let prioritize = |hex, score: u32| {
            if outside_exit(hex) {
                score.saturating_add(penalty)
            } else {
                score
            }
        };
        let ring = |hex| prioritize(hex, distance(hex));
        let cells = group_cells::assign_group_cells(&ranked, movers.len(), ring, |mover, hex| {
            fields[mover]
                .as_ref()
                .and_then(|field| field.distance(hex))
                .map(|score| prioritize(hex, score))
        });
        for (&member, &cell) in movers.iter().zip(&cells) {
            round.assigned[member] = cell;
        }
        round.newly = movers
            .iter()
            .zip(&cells)
            .filter(|(_, cell)| cell.is_none())
            .map(|(&member, _)| member)
            .collect();
        if !round.newly.is_empty() {
            return round;
        }
        // Места остановки: конечные клетки всех идущих и клетки стоящих заняты; разобранный боец занимает своё место.
        let mut taken: std::collections::HashSet<usize> = cells.iter().flatten().copied().collect();
        let standing_cells: Vec<usize> = members
            .iter()
            .enumerate()
            .filter(|&(member, _)| standing[member])
            .filter_map(|(_, &body)| self.try_body(body).map(|placement| placement.hex))
            .collect();
        taken.extend(standing_cells.iter().copied());
        for (&member, cell) in movers.iter().zip(cells) {
            let Some(cell) = cell else { continue };
            let body = members[member];
            // Клетка кучки — его собственная: стоит на ней, приказа нет; раздача не пересчитывается (клетка уже его и в `taken`).
            if self
                .try_body(body)
                .is_some_and(|placement| placement.hex == cell)
            {
                round.orders[member] = Some((cell, Vec::new()));
                continue;
            }
            let reach = reach[member].unwrap_or(0);
            // Обходимые клетки: стоящие товарищи, конечные других и уже разобранные места остановки. Клетки старта ИДУЩИХ не обходятся: они освободятся, а встречу на ходу разводит ожидание ([`Self::group_step_gate`]).
            let avoid: Vec<usize> = taken.iter().copied().filter(|&hex| hex != cell).collect();
            let (route, whole) =
                self.group_member_route(body, cell, members, &standing_cells, &avoid, reach);
            // Где кончится запас — туда и встанет; приказ остаётся к конечной клетке (запас короче — боец «недошедший», как одиночный).
            let natural = route.get(route.len().min(reach).wrapping_sub(1)).copied();
            let stop = group_cells::retreat_target(&route, reach, |hex| {
                hex != cell && taken.contains(&hex)
            });
            match stop {
                Some(stop) => {
                    taken.insert(stop);
                    round.orders[member] = Some(if whole && Some(stop) == natural {
                        (cell, route)
                    } else {
                        eprintln!(
                            "kdrport level {}: group order: body #{body} would stop on a held cell \
                             short of hex {cell} (or a standing mate blocks every way to it) -- \
                             sent to hex {stop} instead",
                            self.level.name
                        );
                        // Путь к месту остановки — начало того же пути.
                        let upto = route
                            .iter()
                            .position(|&hex| hex == stop)
                            .map_or(0, |at| at + 1);
                        (stop, route[..upto].to_vec())
                    });
                }
                None => round.newly.push(member),
            }
        }
        round
    }

    /// Путь члена группы `body` к `cell` ({ВЫВ решение порта}, решение владельца «если прохода совсем нет — остановиться»). Второе — путь доходит до `cell` (`false` — укорочен перед стоящим).
    /// * Сквозь клетки стоящих товарищей (`standing`) путь не идёт никогда: есть путь в их обход — берётся он, какой бы длины ни был.
    /// * Из таких путей предпочтителен обход и всех клеток `avoid` (стоящие, конечные других, их места остановки) — тоже любой длины: товарищ, дошедший до своей клетки раньше, стоит на ней, и ходок встал бы перед ним ([`Self::group_step_gate`]). Только в бою обход не должен отодвигать место остановки: при запасе `reach` клеток недошедший остаток обхода не больше остатка пути в обход одних стоящих (вне боя запас не ограничен — условие всегда выполнено).
    /// * Обойти стоящих нельзя вовсе — путь насквозь ([`Self::player_route_ignoring`]) до последней клетки ПЕРЕД первым стоящим; место остановки на нём выбирает [`group_cells::retreat_target`].
    ///
    /// Недостижимо — пусто.
    fn group_member_route(
        &self,
        body: usize,
        cell: usize,
        members: &[usize],
        standing: &[usize],
        avoid: &[usize],
        reach: usize,
    ) -> (Vec<usize>, bool) {
        let short_of = |route: &[usize]| route.len().saturating_sub(reach);
        let past_standing = self
            .player_route_avoiding(body, cell, members, standing)
            .filter(|route| !route.is_empty());
        if let Some(past_standing) = past_standing {
            let around = self
                .player_route_avoiding(body, cell, members, avoid)
                .filter(|route| !route.is_empty() && short_of(route) <= short_of(&past_standing));
            return (around.unwrap_or(past_standing), true);
        }
        let through = self
            .player_route_ignoring(body, cell, members)
            .unwrap_or_default();
        let upto = through
            .iter()
            .position(|hex| standing.contains(hex))
            .unwrap_or(through.len());
        if upto < through.len() {
            eprintln!(
                "kdrport level {}: group order: body #{body}: a standing mate at hex {} blocks every \
                 way to hex {cell} -- walking only up to the cell before him",
                self.level.name, through[upto]
            );
        }
        let whole = upto == through.len();
        (through[..upto].to_vec(), whole)
    }

    /// Групповой приказ к `target`: клетки раздаёт [`group_cells::assign_group_cells`] (по пути от точки, занятые чужими не выдаются, клетки группы свободны; точка — ближнему, кучка — по наименьшей сумме путей), каждый идёт своим [`Self::order_player_move_on_route`] к клетке из [`Self::plan_group_routes_to`] выбранным там путём; кому досталась его собственная клетка — стоит. Камера следит за ведущим (первым пошедшим). `true` — пошёл хоть один.
    pub(in crate::level::scene) fn order_group_to_hex(&mut self, target: usize) -> bool {
        if self.world.group.is_empty() || self.group_order_locked() {
            eprintln!(
                "kdrport level {}: group order to hex {target} REFUSED (group={:?}, locked={})",
                self.level.name,
                self.world.group,
                self.group_order_locked()
            );
            return false;
        }
        let members = self.world.group.clone();
        let orders = self.plan_group_routes_to(target);
        // Состав приказа известен до первого старта: слежение камерой, которое строит каждый старт, внутри приказа друг у друга не отбирается ([`Self::hand_camera_to_latest_order`]).
        self.movement.group_members.clone_from(&members);
        self.movement.group_walkers.clone_from(&members);
        let mut walkers = Vec::new();
        for (&body, order) in members.iter().zip(orders) {
            let Some((cell, route)) = order else {
                eprintln!(
                    "kdrport level {}: group order: body #{body} gets no free cell near hex {target}",
                    self.level.name
                );
                continue;
            };
            if self
                .try_body(body)
                .is_some_and(|placement| placement.hex == cell)
            {
                // Клетка кучки — его собственная ([`Self::plan_group_round`]): стоит.
                continue;
            }
            if self.order_player_move_on_route(body, cell, &route) {
                walkers.push(body);
            }
        }
        // Камера — за ведущим: слежение остальных ходоков группы снимается.
        if let Some(&leader) = walkers.first() {
            self.rig
                .takes
                .retain(|take| take.owner() == leader || !walkers.contains(&take.owner()));
        }
        let started: Vec<usize> = walkers
            .into_iter()
            .filter(|&body| {
                self.movement
                    .active
                    .iter()
                    .any(|active| active.index == body)
            })
            .collect();
        eprintln!(
            "kdrport level {}: group order to hex {target}: walking {started:?} (YOLO squad_group)",
            self.level.name
        );
        self.movement.group_walkers.clone_from(&started);
        self.movement.group_members = if started.is_empty() {
            Vec::new()
        } else {
            members
        };
        self.movement.group_halt = false;
        self.tag_group_undo(&started);
        !started.is_empty()
    }

    /// Кадр ходьбы: вставший ходок уходит из ходоков группового приказа (новый одиночный приказ ему — уже не групповой: ни двойной щелчок группы, ни групповая остановка его не трогают); приказ закрыт, когда никто из ходоков уже не идёт.
    pub(in crate::level::scene) fn close_finished_group_walk(&mut self) {
        let active = &self.movement.active;
        self.movement
            .group_walkers
            .retain(|&walker| active.iter().any(|walk| walk.index == walker));
        if !self.movement.group_members.is_empty() && !self.group_walk_in_flight() {
            self.movement.group_walkers.clear();
            self.movement.group_members.clear();
            self.movement.group_halt = false;
        }
    }

    /// Занята ли клетка `hex` для остановки ходока группы `walker` другим из состава приказа ([`MovementState::group_members`], не выделение: оно могло сняться посреди ходьбы): стоящий (его клетка), идущий (клетка, куда он вошёл, и его конечная клетка). Конечные клетки разные, а встающие обходят чужие конечные — поэтому идущий дальше в худшем случае встанет на свою. {ВЫВ решение порта}.
    #[must_use]
    pub(in crate::level::scene) fn group_cell_taken(&self, walker: usize, hex: usize) -> bool {
        self.movement
            .group_members
            .iter()
            .copied()
            .filter(|&mate| mate != walker)
            .any(|mate| {
                match self
                    .movement
                    .active
                    .iter()
                    .find(|active| active.index == mate)
                {
                    Some(active) => {
                        let here = active
                            .body
                            .reached_hex()
                            .or_else(|| self.try_body(mate).map(|placement| placement.hex));
                        here == Some(hex) || active.body.path().last() == Some(&hex)
                    }
                    None => self
                        .try_body(mate)
                        .is_some_and(|placement| placement.hex == hex),
                }
            })
    }

    /// Кто из товарищей ходока группы `walker` по составу приказа ([`MovementState::group_members`]) держит гекс `hex` — так, что входить в него сейчас нельзя ({ВЫВ решение порта}); `None` — никто:
    /// * стоящий товарищ (без ходьбы: дошёл, встал, не шёл) стоит на нём — [`GroupHold::Standing`];
    /// * идущий товарищ в нём (вошёл, [`crate::logic::movement::MovingBody::reached_hex`]; ещё не вошедший никуда — клетка старта) — [`GroupHold::Walking`];
    /// * идущий товарищ, стоящий раньше по составу приказа, идёт в него ([`crate::logic::movement::MovingBody::heading_hex`]) — из двоих, сходящихся в один гекс, уступает поздний; тоже [`GroupHold::Walking`].
    ///
    /// Держат оба вида — ответ [`GroupHold::Standing`]: стоящий не уйдёт.
    #[must_use]
    pub(in crate::level::scene) fn group_hex_holder(
        &self,
        walker: usize,
        hex: usize,
    ) -> Option<GroupHold> {
        let members = &self.movement.group_members;
        let rank = members.iter().position(|&mate| mate == walker);
        let mut holder = None;
        for (mate_rank, &mate) in members.iter().enumerate() {
            if mate == walker {
                continue;
            }
            match self
                .movement
                .active
                .iter()
                .find(|active| active.index == mate)
            {
                Some(active) => {
                    let here = active
                        .body
                        .reached_hex()
                        .or_else(|| self.try_body(mate).map(|placement| placement.hex));
                    let first = rank.is_none_or(|rank| mate_rank < rank);
                    if here == Some(hex) || (first && active.body.heading_hex() == Some(hex)) {
                        holder = Some(GroupHold::Walking);
                    }
                }
                None => {
                    if !self.is_gone(mate)
                        && self
                            .try_body(mate)
                            .is_some_and(|placement| placement.hex == hex)
                    {
                        return Some(GroupHold::Standing);
                    }
                }
            }
        }
        holder
    }

    /// Шаг ходока группы в слоте `slot` в реальном времени ({ВЫВ решение порта}, YOLO «группа отряда»), по тому, кто держит гексы впереди ([`Self::group_hex_holder`]):
    /// * гекс, к которому он идёт, держит СТОЯЩИЙ товарищ — встать на своей клетке сейчас же ([`GroupStep::Stop`], решение владельца «нет прохода — остановиться»); так же, если стоящий держит гекс после него, а на гексе, к которому идёт, встать нельзя (клетка другого из группы, [`Self::group_cell_taken`]);
    /// * гекс, к которому он идёт, держит ИДУЩИЙ товарищ — стоять (без шага и списания, тело играет «стоять»);
    /// * держат гекс после него — дойти до центра своего и там встать (ждать или остановиться — решит следующий кадр);
    /// * иначе — обычный шаг. Не ходок группового приказа, доворот на месте — обычный шаг.
    ///
    /// Страховка от взаимного ожидания (встречные идущие): прождав подряд `tactical.group_wait_seconds` ([`crate::core::tuning`]), ходок идёт насквозь, пока не войдёт в гекс, которого ждал. Стоящего страховка не касается — перед ним встают. Исключение: собственную клетку ходока держит другой из группы (идёт через конечную клетку товарища), встать на ней нельзя — тогда ждёт и проходит страховкой, как перед идущим (двое на одной клетке хуже).
    pub(in crate::level::scene) fn group_step_gate(&mut self, slot: usize, dt: f32) -> GroupStep {
        let Some(active) = self.movement.active.get(slot) else {
            return GroupStep::Free;
        };
        let walker = active.index;
        if !self.movement.group_walkers.contains(&walker)
            || active.body.progress() != movement::Progress::Walking
        {
            return GroupStep::Free;
        }
        let traveled = active.body.hexes_traveled();
        let heading = active.body.heading_hex();
        let after = active.body.hex_after_heading();
        let here = active
            .body
            .reached_hex()
            .unwrap_or_else(|| self.body(walker).hex);
        let mut wait = active.group_wait;
        if wait.pass_until.is_some_and(|until| traveled >= until) {
            wait.pass_until = None;
        }
        let ahead = heading.and_then(|hex| self.group_hex_holder(walker, hex));
        let beyond = after.and_then(|hex| self.group_hex_holder(walker, hex));
        let can_stop_here = !self.group_cell_taken(walker, here);
        let step = if wait.pass_until.is_some() {
            GroupStep::Free
        } else if can_stop_here
            && (ahead == Some(GroupHold::Standing)
                || (ahead.is_none()
                    && beyond == Some(GroupHold::Standing)
                    && heading.is_some_and(|hex| self.group_cell_taken(walker, hex))))
        {
            GroupStep::Stop
        } else if ahead.is_some() {
            wait.secs += dt;
            if wait.secs >= crate::core::tuning::tuning().tactical.group_wait_seconds {
                eprintln!(
                    "kdrport level {}: body #{walker}: waited {:.1} s for a mate at hex {heading:?} \
                     -- walking through (YOLO squad_group)",
                    self.level.name, wait.secs
                );
                wait.pass_until = Some(traveled + 1);
                GroupStep::Free
            } else {
                GroupStep::Wait
            }
        } else if beyond.is_some() {
            GroupStep::ToCentre
        } else {
            GroupStep::Free
        };
        if step != GroupStep::Wait {
            wait.secs = 0.0;
        }
        wait.waiting = step == GroupStep::Wait;
        if let Some(active) = self.movement.active.get_mut(slot) {
            active.group_wait = wait;
        }
        step
    }

    /// Слот `slot` — ходок группового приказа, а группа уже встала (один из группы заметил врага, [`Self::interrupt_walk_at_hex`], или начался бой при параллельных приказах): снять ходьбу тем же финишем, что у обрыва, без сообщения — `enemy_spotted` пишет только заметивший. `true` — слот снят. {ВЫВ решение порта}: у оригинала группового приказа игрока нет.
    ///
    /// Встаёт ходок, как обрыв оригинала, только на вошедшей клетке: `entered` — в этом шаге он вошёл в новую клетку (зовёт насос шага, [`Self::pump_walk_slot`]); иначе — лишь ещё не тронувшийся с места (доворот на старте). Место — [`Self::halt_group_walker`].
    pub(in crate::level::scene) fn halt_pending_group_mate(
        &mut self,
        slot: usize,
        entered: bool,
    ) -> bool {
        if !self.movement.group_halt {
            return false;
        }
        let Some(active) = self.movement.active.get(slot) else {
            return false;
        };
        if !self.movement.group_walkers.contains(&active.index) {
            return false;
        }
        if !entered && !self.group_walker_unmoved(slot) {
            return false;
        }
        self.halt_group_walker(slot, "the group halts", "group_halt")
    }

    /// Ходок в слоте `slot` ещё не тронулся с места (доворот на старте).
    fn group_walker_unmoved(&self, slot: usize) -> bool {
        self.movement.active.get(slot).is_some_and(|active| {
            let start = self
                .try_body(active.index)
                .map(|placement| placement.position);
            active.body.hexes_traveled() == 0 && start == Some(active.body.position().to_array())
        })
    }

    /// Снять ходьбу ходока группы в слоте `slot` на клетке, в которую он вошёл последней (до первого шага — клетка старта), тем же финишем, что у обрыва ([`Self::halt_walk_at_hex`]). Место — центр клетки, а не точка сплайна, проскочившая центр за кадр или ушедшая к следующей клетке: тело не стоит между клетками; не тронувшийся с места стоит, где стоял. На клетке другого из группы ([`Self::group_cell_taken`]) не встаёт — `false`, ходьба идёт дальше. `why` — строка лога, `trace` — имя записи трассы.
    fn halt_group_walker(&mut self, slot: usize, why: &str, trace: &str) -> bool {
        let unmoved = self.group_walker_unmoved(slot);
        let Some(active) = self.movement.active.get(slot) else {
            return false;
        };
        let walker = active.index;
        let hex = active
            .body
            .reached_hex()
            .unwrap_or_else(|| self.body(walker).hex);
        // На клетке другого из группы не встаёт: идёт дальше, вопрос повторится на следующей вошедшей клетке.
        if self.group_cell_taken(walker, hex) {
            return false;
        }
        let position = if unmoved {
            active.body.position()
        } else {
            self.world
                .sealed_grid
                .as_ref()
                .and_then(|grid| grid.hexes.get(hex))
                .map_or(active.body.position(), |cell| Vec3::from_array(cell.center))
        };
        let active = self.movement.active.remove(slot);
        if active.run_accuracy {
            self.apply_run_accuracy_fall(walker, active.body.hexes_traveled());
        }
        eprintln!(
            "kdrport level {}: body #{walker}: {why} -- halting at hex {hex} (YOLO squad_group)",
            self.level.name
        );
        self.note_trace(trace, Some(walker), None, format!("hex={hex}"));
        self.halt_walk_at_hex(walker, hex, position, active.body.facing());
        true
    }

    /// [`GroupStep::Stop`]: ходок в слоте `slot` встаёт перед стоящим товарищем на своей клетке ([`Self::halt_group_walker`]). `true` — слот снят. Запись «недошедшего» (бой) остаётся, какой её сделал приказ: путь длиннее запаса — записан, иначе нет.
    pub(in crate::level::scene) fn stop_group_walker_before_mate(&mut self, slot: usize) -> bool {
        self.halt_group_walker(slot, "a standing mate blocks the way", "group_stop")
    }

    /// Менеджер курсора при группе (и при Shift над своим бойцом с опцией — выбор): над интерфейсом — как был; над своим бойцом — выбор (щелчок выделит только его); над голой клеткой (и проходимой платформой лифта) — ход; иначе (враг, чужой, дверь, шкаф, предмет, промах) — ничего: групповой стрельбы и действий нет. Цепочка оригинала при пустом выборе отвечает «выбор» над чем угодно, поэтому цель разбирается здесь — тем же ответом трассы, что у цепочки ([`Self::cursor_target`]). Без группы — `chosen` как есть.
    #[must_use]
    pub(in crate::level::scene) fn group_cursor_manager(
        &self,
        chosen: CursorManager,
    ) -> CursorManager {
        if chosen == CursorManager::Menu {
            return chosen;
        }
        // {ВЫВ решение порта} Shift над своим бойцом (с опцией) — выбор с его именем, как без Shift: щелчок добавит его в группу или уберёт ([`Self::shift_click_squad_body`]). Цепочка оригинала при одиночном выбранном отвечала бы поворотом (`0x56ED80`, [`CursorManager::Rotate`]); над полом поворот остаётся.
        if let Some(Pick::Body { id, .. }) = self.cursor.pick {
            if self.shift_picks_group_member(id as usize) {
                return CursorManager::Select;
            }
        }
        if self.world.group.is_empty() || !self.squad_group_on() {
            return chosen;
        }
        match self.cursor.pick {
            Some(Pick::Body { id, .. })
                if self
                    .world
                    .entities
                    .entry(id as usize)
                    .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD) =>
            {
                CursorManager::Select
            }
            _ => match self.cursor_target() {
                CursorTarget::Hex | CursorTarget::Named { walkable: true }
                    if self.cursor_target_hex().is_some() =>
                {
                    CursorManager::Move
                }
                _ => CursorManager::Null,
            },
        }
    }
    /// {ВЫВ решение порта} R/S/W при группе: каждому члену по обычным правилам ([`Self::switch_posture`]: в бою каждый платит свои очки, кому не хватает — без изменений). R: хоть один не бежит — бегут все, иначе все на шаг. S: хоть один стоит — садятся все, иначе встают все. W: встают все. `false` — группы нет, клавишу разбирает одиночный путь.
    pub(in crate::level::scene) fn group_stance_key(&mut self, key: HotKey) -> bool {
        if self.world.group.is_empty() {
            return false;
        }
        if self.player_input_locked() {
            return true;
        }
        let members = self.world.group.clone();
        match key {
            HotKey::Run => {
                let all_run = members
                    .iter()
                    .all(|&body| self.body(body).gait == movepoints::Gait::Run);
                for body in members {
                    if all_run {
                        self.switch_to_stand(body);
                    } else {
                        self.switch_to_run(body);
                    }
                }
            }
            HotKey::Crouch => {
                let any_standing = members
                    .iter()
                    .any(|&body| !self.body(body).stance.is_crouching());
                for body in members {
                    if any_standing {
                        self.switch_to_sit(body);
                    } else {
                        self.switch_to_stand(body);
                    }
                }
            }
            HotKey::StandUp => {
                for body in members {
                    self.switch_to_stand(body);
                }
            }
            _ => return false,
        }
        true
    }
}
