//! Тактика: посадка и высадка из техники, цена перевозки.

use crate::level::scene::*;

impl GameScene {
    // Дверь посадки и высадки (HumanShipmentManager / LandingCursorMgr).

    /// Трамвай/автобус (поведение `bus(...)` строки `ai.txt`), в который пускают, как в ничейную технику: у доремастера всегда, у остальных игр — по галке YOLO [`crate::core::config::YOLO_BOARD_TRAMS_KEY`] (решение владельца).
    /// У ремастера скриптовый трамвай `city_bus_02` — сторона `2` (`team=enemy`, `spawnz` её применяет), и оригинал его не пускает дважды: курсор посадки `test al,0xD` (`0x573542`) и слот 3 `sub_5804D0` (сторона носителя `1` или равна стороне пассажира).
    pub(in crate::level::scene) fn boards_as_unowned(&self, carrier: usize) -> bool {
        let is_bus = self
            .try_body(carrier)
            .is_some_and(|placement| matches!(placement.behaviour, ai_table::Behaviour::Bus(_)));
        is_bus
            && (self.level.assets.game() == crate::core::game_dir::GameKind::PreRemaster18
                || yolo_on(crate::core::config::YOLO_BOARD_TRAMS_KEY))
    }

    /// Сторона носителя для проверок посадки (`sub_516670`): трамвай, в который пускают ([`Self::boards_as_unowned`]), отвечает как ничейный (`1`).
    pub(in crate::level::scene) fn boarding_team_of(&self, carrier: usize) -> u8 {
        if self.boards_as_unowned(carrier) {
            return registry::TEAM_CREATED;
        }
        self.world
            .entities
            .entry(carrier)
            .map_or(0, |entry| entry.word().team())
    }

    /// Цена посадки в технику — [`crate::logic::unit_inv::UnitInv::movepoints_for_shipment`] (`dword_703F4C`); нет `unit_inv.txt` — нет и цены, как у [`Self::rotate_to_cursor`].
    pub(in crate::level::scene) fn shipment_price(&self) -> i32 {
        self.level
            .unit_inv
            .map_or(0, |inv| inv.movepoints_for_shipment)
    }

    /// Цена высадки из техники — [`crate::logic::unit_inv::UnitInv::movepoints_for_landing`] (`dword_703F50`, та же фабрика `sub_5AD740`).
    pub(in crate::level::scene) fn landing_price(&self) -> i32 {
        self.level
            .unit_inv
            .map_or(0, |inv| inv.movepoints_for_landing)
    }

    /// Проверка МП посадки/высадки ≙ `sub_564520` `[0x564B00]`: в бою `*(*(ctx(груз)+0x4C)+0xC) < цена` → `gf_no_mps`, действия нет. Вне боя цена не спрашивается вовсе (`sub_5C3800`, тот же признак боя, что у [`Self::rotate_to_cursor`]).
    pub(in crate::level::scene) fn the_passenger_cannot_afford(
        &self,
        passenger: usize,
        price: i32,
    ) -> bool {
        if !self.world.combat.current {
            return false;
        }
        self.try_body(passenger)
            .and_then(|placement| placement.current_mp)
            .is_none_or(|mp| mp < price)
    }

    /// Списание цены посадки/высадки: обе активности собираются со словом `0x8083` (`sub_567DF0` → `sub_5AE1B0(.., 0x8083)`, `{ДИЗ 0x5AD740}` то же), бит `0x1` ставит `UpdateMPDrv` (`sub_5BF9C0`) с ценой `dword_703F4C`/`dword_703F50` на ПАССАЖИРА.
    /// Тратит, как всякий `UpdateMPDrv`, только в бою ([`crate::logic::movepoints::spend_mp`]: боевой гейт и зажим нулём).
    fn charge_the_passenger(&mut self, passenger: usize, price: i32) {
        let combat = self.world.combat.current;
        if let Some(mp) = self
            .try_body_mut(passenger)
            .and_then(|placement| placement.current_mp.as_mut())
        {
            *mp = crate::logic::movepoints::spend_mp(*mp, price, combat);
        }
    }

    /// ≙ `ShipmentCursorMgr::click` (`sub_5692F0`): клик при `Shipment`-курсоре над техникой.
    /// Цепочка: `sub_569A30` (синглтон `HumanShipmentManager`) → `sub_56C030` (пара «пассажир,
    /// транспорт») → `sub_56AE20` (подойти → повернуться → сделать):
    ///
    /// | фаза | у оригинала | здесь |
    /// |---|---|---|
    /// | проверки цены/дальности/места | `test` `sub_564520`: `gf_no_mps` → `gf_no_hum`/`gf_no_veh` → `gf_out_of_rng` → `gf_full_veh` | первые три — в этом методе (веса `sub_561280`/`sub_52CBC0`/`sub_514A40`), `gf_no_hum`/`gf_no_veh` недостижимы — их ставит сам селектор курсора |
    /// | подойти | слот 1 `sub_5683A0` → `Activity 0x8FBB` | [`Self::start_shipment_approach`] |
    /// | повернуться | слот 3 `sub_5687D0` → `TurnActivity` | [`Self::finish_shipment_approach`] |
    /// | сесть | слот 2 `sub_567DF0` → `ShipmentActivity` | [`GameScene::board_carrier`] (та же дверь, что у `sub_516E60` → слот 4 `sub_581EC0`) |
    ///
    /// ⛔ Порога «не умеешь водить» среди отказов НЕТ (ключа в `str_res.txt` нет): провал
    /// [`carrier::takes_the_wheel`] молча оставляет бойца пассажиром, как у оригинала.
    pub(in crate::level::scene) fn board_at_cursor(&mut self) {
        // Выделен не сам, цель под курсором: проверка та же, что у use-ветки.
        let Some(target) = self.body_at_cursor() else {
            return;
        };
        let Some(passenger) = self.world.selected else {
            return;
        };
        // `gf_no_veh`: транспорт — техника. Селектор не-технику сюда не пускает (ветка `is_shipment`); проверка повторена, потому что метод зовут и не через курсор (как у [`Self::start_use_approach`]).
        if !self
            .try_body(target)
            .is_some_and(|placement| placement.is_tech)
        {
            self.post_str_res("gf_no_veh");
            return;
        }
        // МП: в бою посадка стоит `movepoints_for_shipment` очков ПАССАЖИРА (UpdateMPDrv у `ShipmentActivity` декорирует «груз»). Цена из образа — 8 (`dword_703F4C`, в файле ключа нет); списывается при посадке ([`Self::charge_the_passenger`]).
        let price = self.shipment_price();
        if self.the_passenger_cannot_afford(passenger, price) {
            self.post_str_res("gf_no_mps");
            return;
        }
        // Достижимость (`sub_52CBC0`) и место (`sub_514A40`) — в порядке `sub_564520`: дальность раньше вместимости. Вместимость спрашивает то же, что слот 3 стратегии ([`carrier::can_board`]): оригинал ею гейтит наведение, порт ещё и клик.
        let (actor_hex, target_hex) = (
            self.try_body(passenger).map(|body| body.hex),
            self.try_body(target).map(|body| body.hex),
        );
        let (Some(actor_hex), Some(target_hex)) = (actor_hex, target_hex) else {
            return;
        };
        let goal = self.use_approach_goal(actor_hex, target, target_hex);
        let Some(goal_hex) = goal else {
            eprintln!(
                "kdr level {}: vehicle #{target} at hex {target_hex} is unreachable from hex \
                 {actor_hex} -- sub_52CBC0 refuses, gf_out_of_rng",
                self.level.name
            );
            self.post_str_res("gf_out_of_rng");
            return;
        };
        let capacity = self
            .try_body(target)
            .map_or(0, |placement| placement.carrier_capacity);
        let (carrier_team, passenger_team) = (
            self.boarding_team_of(target),
            self.world
                .entities
                .entry(passenger)
                .map_or(0, |entry| entry.word().team()),
        );
        if !carrier::can_board(
            self.carrier_of(passenger).is_some(),
            carrier_team,
            passenger_team,
            capacity,
            self.crew_count_of(target),
        ) {
            self.post_str_res("gf_full_veh");
            return;
        }
        self.start_shipment_approach(passenger, target, actor_hex, goal_hex);
    }

    /// Слот 1 `HumanShipmentManager` (`sub_5683A0`): построить ходьбу к намеченной клетке и отложить посадку до прибытия. Маршрут ведёт НЕ на клетку машины: `sub_5683A0` берёт `from` блокировщик-записи цели — та же семантика подхода, что у use- и hack-менеджеров.
    pub(in crate::level::scene) fn start_shipment_approach(
        &mut self,
        passenger: usize,
        carrier: usize,
        actor_hex: usize,
        goal_hex: usize,
    ) {
        let route = self.world.sealed_grid.as_ref().and_then(|sealed| {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
            field.path_to(sealed, goal_hex)
        });
        let Some(route) = route else {
            self.post_str_res("gf_out_of_rng");
            return;
        };
        let pending = PendingShipment {
            passenger,
            carrier,
            goal_hex,
        };
        if route.is_empty() {
            // Боец уже в намеченной клетке: подхода нет, слот 2 срабатывает сразу.
            self.finish_shipment_approach(pending);
            return;
        }
        // Подход несёт ТОТ ЖЕ `0x8FBB` {ДИЗ 0x5686D6}, что приказ идти и подход к собеседнику.
        if !self.start_move_along(passenger, &route, activity::MASK_MOVE_PLAYER) {
            // Мувер отказался — клик съеден (как у use-подхода).
            return;
        }
        eprintln!(
            "kdr level {}: body #{passenger} walks {} hexes to board #{carrier} (goal hex \
             {goal_hex}) -- ShipmentActivity fires on arrival (sub_56AE20 -> sub_567DF0)",
            self.level.name,
            route.len()
        );
        self.approaches.shipment = Some(pending);
    }

    /// Слоты 3 и 2 по прибытии: повернуться к машине (`sub_5687D0` → `atan2` → `TurnActivity`, `sub_5AE170`/`sub_5ADFC0`) и сесть (`sub_567DF0` → `ShipmentActivity`, срок `0.0`: сажает на первом же тике при свободном контексте).
    /// ОТСТУПЛЕНИЕ: поворот и посадка стартуют в один кадр («повернулся заказом, сел сразу»), у оригинала посадка ждёт конца `TurnActivity`; видна только разница порядка анимаций. `queue_rotation` даёт `false` (сел вплотную, разворота нет) — на посадку это не влияет.
    pub(in crate::level::scene) fn finish_shipment_approach(&mut self, pending: PendingShipment) {
        let Some(reached) = self.try_body(pending.passenger).map(|body| body.hex) else {
            return;
        };
        if !self.use_target_adjacent(pending.passenger, pending.carrier) {
            eprintln!(
                "kdr level {}: body #{} stopped at hex {reached}, not adjacent to vehicle #{} -- \
                 no boarding (sub_570460's own wave re-ask, slot 4 of the manager)",
                self.level.name, pending.passenger, pending.carrier
            );
            return;
        }
        // Слот 3. Цена поворота — константа оригинала `1` (`sub_5ADFC0`), то есть `TurnActivity` с биллингом: [`activity::MASK_ROTATE_CLICK`] несёт бит 0.
        if let Some(wanted) = self.facing_from_body_to(pending.passenger, pending.carrier) {
            self.queue_rotation(pending.passenger, wanted, activity::MASK_ROTATE_CLICK);
        }
        // Слот 2 → ShipmentActivity (срок 0) → `sub_516E60` → слот 4 стратегии.
        self.note_activity_started(pending.passenger);
        let boarded = self.board_carrier(pending.carrier, pending.passenger);
        if boarded {
            let price = self.shipment_price();
            self.charge_the_passenger(pending.passenger, price);
            self.hand_selection_to_carrier(pending.carrier);
        }
        eprintln!(
            "kdr level {}: body #{} boarding #{} at hex {reached}: {} (sub_567DF0)",
            self.level.name,
            pending.passenger,
            pending.carrier,
            if boarded { "seated" } else { "refused" },
        );
    }

    /// Слот 6 `HumanShipmentManager` (`sub_56FD90`, после посадки): носитель стороны игрока (`sub_516670 == 4`) становится выделенным (`sub_56B0E0(форма, носитель, 0)`, второй аргумент 0 — без кода «принял приказ»); чужой — выделение снимается (`Deselector` + `GameForm+0x30 = 0`). {ДИЗ 0x56FD90}
    /// ОТСТУПЛЕНИЕ: второй вызов слота — `sub_56C890` (внесение носителя в шестиместный список `GameForm+156` со счётчиком) — не перенесён: у порта панели этого списка нет.
    fn hand_selection_to_carrier(&mut self, carrier: usize) {
        let ours = self
            .world
            .entities
            .entry(carrier)
            .is_some_and(|entry| entry.word().team() == registry::TEAM_PLAYER_SQUAD);
        if ours {
            self.select(carrier);
        } else {
            self.world.selected = None;
        }
    }

    /// ≙ `LandingCursorMgr::click` (`sub_569020`): клик при `Landing`-курсоре — «выйти из техники здесь». Селектор даёт `Landing` сидящему в машине выделенному бойцу над любой не-своей-стороной целью, и клик несёт КЛЕТКУ ВЫХОДА (`this+1/+2` менеджера) в активность `sub_5AD740(сущность, клетка, 0x8083)`.
    /// Клетка выхода у порта: свободная под курсором; если её нет (тело) или занята — ближайшая к курсору из свободных вокруг габарита носителя ([`carrier::drop_cells`], тот же список, что у `sub_598770`). Правило выбора клетки у `Landing`-активности не разобрано — расхождение.
    /// Цена — [`Self::the_passenger_cannot_afford`] с [`crate::logic::unit_inv::UnitInv::movepoints_for_landing`]: `gf_no_mps` в бою; цена из образа — 8, списывается при выходе ([`Self::charge_the_passenger`]).
    pub(in crate::level::scene) fn alight_at_cursor(&mut self) {
        let Some(passenger) = self.world.selected else {
            return;
        };
        let Some(carrier) = self.carrier_of(passenger) else {
            return;
        };
        let price = self.landing_price();
        if self.the_passenger_cannot_afford(passenger, price) {
            self.post_str_res("gf_no_mps");
            return;
        }
        let cursor_hex = match self.cursor.pick {
            Some(Pick::Hex { hex, .. }) => Some(hex),
            _ => None,
        };
        let Some(grid) = self.world.grid.as_ref() else {
            return;
        };
        let Some(placement) = self.try_body(carrier) else {
            return;
        };
        let (carrier_hex, rings) = (placement.hex, placement.footprint_rings);
        // ⛔ «Занята», а не «пуста» — тот же разворот смысла, что в [`Self::drop_all_passengers`] (`{ДИЗ 0x55C5E9}`: годится клетка с нулевым полем занятости).
        let occupied: Vec<bool> = self
            .occupancy_by_hex()
            .iter()
            .map(Option::is_some)
            .collect();
        // Точка, ОТ которой меряется «ближайшая» клетка: курсор, а без него сам выходящий пассажир.
        let from_xy: [f32; 2] = cursor_hex
            .and_then(|hex| grid.coords(hex))
            .map(|(x, y)| [x as f32, y as f32])
            .or_else(|| {
                let here = self.try_body(passenger)?.hex;
                let (x, y) = grid.coords(here)?;
                Some([x as f32, y as f32])
            })
            .unwrap_or([0.0, 0.0]);
        let nearest_to_cursor = |cells: &[usize]| -> Option<usize> {
            cells.iter().copied().min_by(|&a, &b| {
                let distance = |hex: usize| {
                    let (x, y) = grid.coords(hex).unwrap_or((0, 0));
                    (x as f32 - from_xy[0]).powi(2) + (y as f32 - from_xy[1]).powi(2)
                };
                distance(a).total_cmp(&distance(b))
            })
        };
        // Клетка выхода — ТОЛЬКО из круга вокруг габарита НОСИТЕЛЯ (`carrier::drop_cells`, тот же список, что у `sub_598770`/`sub_55C0D0`). «Свободная клетка курсора» отпускала бойца на любой хекс карты, а курсор при `Landing` лишь ВЫБИРАЕТ ближайшую клетку круга.
        let target = nearest_to_cursor(&carrier::drop_cells(grid, &occupied, carrier_hex, rings));
        let Some(cell) = target else {
            eprintln!(
                "kdr level {}: no free drop cell around vehicle #{carrier} for body \
                 #{passenger} -- staying aboard",
                self.level.name
            );
            return;
        };
        // Активность высадки `sub_5AD740` → слот 5 стратегии (`sub_5814D0`) + постановка на клетку (`sub_547930` + `sub_55CD10`); у порта обе двери уже есть.
        self.note_activity_started(passenger);
        self.unboard_passenger(carrier, passenger);
        self.charge_the_passenger(passenger, price);
        self.place_body_on_hex(passenger, cell);
        // Фигура возвращается на карту — финал Landing-активности `sub_582180` показывает её ({ДИЗ 0x582391}).
        self.unpark_figure(passenger);
        eprintln!(
            "kdr level {}: body #{passenger} alights from #{carrier} onto hex {cell} \
             (sub_569020 -> sub_5AD740)",
            self.level.name
        );
    }
}

/// Отложенная ПОСАДКА в технику — близнец [`PendingUse`]/[`PendingHack`]: `HumanShipmentManager` (`0x693E68`) делит с ними протокол слотов, и его слот 1 (`sub_5683A0`) — тот же построитель подхода. Сама посадка (слот 2, `sub_567DF0` → `ShipmentActivity` → [`GameScene::board_carrier`]) ждёт прибытия.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) struct PendingShipment {
    /// Кто садится — выделенный боец (`this+1` менеджера).
    pub(in crate::level::scene) passenger: usize,
    /// В какую технику (`this+2` менеджера).
    pub(in crate::level::scene) carrier: usize,
    /// Клетка, записанная волной рядом с машиной ([`crate::logic::path::Blocker::from`] через [`GameScene::use_approach_goal`]); на неё строился маршрут подхода.
    pub(in crate::level::scene) goal_hex: usize,
}
