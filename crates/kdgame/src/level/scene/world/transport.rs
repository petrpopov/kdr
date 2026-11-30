//! {РЕШ YOLO} Техника отряда на переходе между картами: кого везём, что помним о брошенном.
//!
//! Правила — [`crate::logic::transport_carry`], память — [`crate::logic::vehicle_memory`]. Решение
//! принимает УХОДЯЩАЯ карта (здесь видны участок ухода и след машины), исполняет снос захода новой
//! карты (`level_enter_sweep`), сажает расстановка (`load_population`).

use crate::level::scene::*;
use crate::logic::transport_carry::{self, Candidate, Rules, Verdict};
use crate::logic::vehicle_memory;

struct TransportCheck<'a> {
    number: usize,
    name: &'a str,
    relevant: bool,
    on_exit: bool,
    verdict: Verdict,
}

impl GameScene {
    /// Что везём в этой игре: машины — у доремастера всегда (`{ДИЗ 0x55A360}`), у 1.64 по галке;
    /// роботов — только по галке.
    #[must_use]
    pub(in crate::level::scene) fn transport_rules(&self) -> Rules {
        Rules {
            vehicles: self.level.assets.game() == crate::core::game_dir::GameKind::PreRemaster18
                || crate::core::yolo::flag(crate::core::config::CARRY_TRANSPORT_KEY),
            robots: crate::core::yolo::flag(crate::core::config::CARRY_ROBOTS_KEY),
        }
    }

    /// Машины с пассажирами отряда, для которых нужна вся площадка, не только центр.
    pub(in crate::level::scene) fn crewed_vehicle_footprints(&self) -> Vec<(usize, Vec<usize>)> {
        let Some(grid) = self
            .world
            .grid
            .as_ref()
            .filter(|_| self.transport_rules().vehicles)
        else {
            return Vec::new();
        };
        self.world
            .entities
            .walk(
                registry::KIND_VEHICLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .filter_map(|(_, entry)| {
                let body = entry.payload();
                let placement = body.placement();
                (body.player_aboard > 0
                    && placement.is_tech
                    && !placement.is_robot
                    && !placement.is_gone())
                .then(|| {
                    (
                        placement.hex,
                        spawn_runtime::footprint_hexes(
                            grid,
                            placement.hex,
                            placement.footprint_rings,
                        ),
                    )
                })
            })
            .collect()
    }

    pub(in crate::level::scene) fn transport_exit_warning(
        &self,
        slot: u8,
        carry_slot: Option<u8>,
        destination: &str,
    ) -> Option<String> {
        let checks = self.transport_checks(Some(slot));
        let mut waiting_at_exit = checks.iter().filter(|check| {
            check.on_exit && matches!(check.verdict, Verdict::Carried | Verdict::NotWhollyOnExit)
        });
        if carry_slot.is_none() {
            if waiting_at_exit.next().is_some() {
                return Some(format!(
                    "При смене эпизода техника не переедет. Перейти в {destination}?"
                ));
            }
        } else if waiting_at_exit.any(|check| check.verdict == Verdict::NotWhollyOnExit) {
            return Some(format!(
                "Машина не помещается в зоне выхода. Оставить её и перейти в {destination} пешком?"
            ));
        }
        None
    }

    fn transport_checks(&self, slot: Option<u8>) -> Vec<TransportCheck<'_>> {
        let rules = self.transport_rules();
        if !rules.vehicles && !rules.robots {
            return Vec::new();
        }
        let Some(grid) = self.world.grid.as_ref() else {
            return Vec::new();
        };
        let zone: Option<Vec<usize>> =
            slot.map(|slot| CrossingPoints::from_grid(grid).hexes(slot).to_vec());
        let mut checks = Vec::new();
        for (number, entry) in self.world.entities.walk(
            registry::KIND_VEHICLE,
            registry::ANY_TEAM,
            registry::ANY_PLACE,
        ) {
            let body = entry.payload();
            let placement = body.placement();
            if placement.is_gone() {
                continue;
            }
            let candidate = Candidate {
                is_robot: placement.is_robot,
                ours: entry.word().team() == registry::TEAM_PLAYER_SQUAD,
                player_aboard: body.player_aboard,
                hex: placement.hex,
                footprint: crate::logic::spawn_runtime::footprint_hexes(
                    grid,
                    placement.hex,
                    placement.footprint_rings,
                ),
            };
            checks.push(TransportCheck {
                number,
                name: &placement.sys_name,
                relevant: candidate.ours || candidate.player_aboard > 0,
                on_exit: zone
                    .as_ref()
                    .is_some_and(|zone| zone.contains(&candidate.hex)),
                verdict: transport_carry::verdict(&candidate, zone.as_deref(), rules),
            });
        }
        checks
    }

    /// Номера техники, которая уедет с отрядом через участок `slot` внутри эпизода.
    /// `None` запрещает перенос: уход скриптом или смена эпизода.
    #[must_use]
    pub(in crate::level::scene) fn transport_to_carry(&self, slot: Option<u8>) -> Vec<usize> {
        let mut carried = Vec::new();
        for check in self.transport_checks(slot) {
            // Чужая и ничья техника без бойцов — обычное население, о ней журнал молчит.
            if check.verdict != Verdict::OptionOff && check.relevant {
                eprintln!(
                    "kdrport level {}: техника #{} {} -- {}",
                    self.level.name,
                    check.number,
                    check.name,
                    check.verdict.reason()
                );
            }
            if check.verdict == Verdict::Carried {
                carried.push(check.number);
            }
        }
        carried
    }

    /// Уход с карты: решить, кто едет, положить список рядом с реестром и обновить память машин.
    /// Зовётся до сдачи реестра ([`Self::stow_entities_for_arrival`]).
    pub(in crate::level::scene) fn pack_transport(&mut self, slot: Option<u8>) {
        let carried = self.transport_to_carry(slot);
        self.remember_vehicles_on_leave(&carried);
        crate::level::scene::entities::stow_carried_transport(carried);
    }

    /// Память машин на уходе: увозимая — «едет с отрядом», оставшаяся, в которой ездил отряд, —
    /// «ждёт здесь» (с галкой `port.yolo.keep_vehicles`) или забыта (без неё дом поставит её
    /// снова, как у оригинала).
    fn remember_vehicles_on_leave(&mut self, carried: &[usize]) {
        let keep = crate::core::yolo::flag(crate::core::config::KEEP_VEHICLES_KEY);
        let level = self.level.name.clone();
        let numbers: Vec<usize> = self
            .world
            .entities
            .walk(
                registry::KIND_VEHICLE,
                registry::ANY_TEAM,
                registry::ANY_PLACE,
            )
            .map(|(number, _)| number)
            .collect();
        for number in numbers {
            let Some(placement) = self.try_body(number) else {
                continue;
            };
            if placement.is_gone() || placement.is_robot {
                continue;
            }
            let rides = carried.contains(&number);
            // Сейв, снятый до памяти машин, номера не несёт: увозимую машину заводим здесь.
            let id = match placement.kept_car {
                Some(id) => id,
                None if rides => {
                    let (record, person) = (placement.record, placement.sys_name.clone());
                    let id =
                        vehicle_memory::with(|memory| memory.register(&level, record, &person));
                    self.body_mut(number).kept_car = Some(id);
                    id
                }
                None => continue,
            };
            let placement = self.body(number);
            let parked = vehicle_memory::Parked {
                level: level.to_ascii_lowercase(),
                hex: placement.hex,
                facing_degrees: placement.facing_degrees,
                health: placement.health.map(|health| health.current),
            };
            vehicle_memory::with(|memory| {
                if rides {
                    memory.carried(id);
                } else {
                    memory.left_behind(id, parked, keep);
                }
            });
            if !rides {
                eprintln!(
                    "kdrport level {level}: машина #{number} {} остаётся{}",
                    placement.sys_name,
                    if keep {
                        " и будет ждать здесь"
                    } else {
                        ""
                    }
                );
            }
        }
    }

    /// Машина, в которую сел боец отряда, заводится в памяти машин (один раз за жизнь машины).
    pub(in crate::level::scene) fn note_squad_boarded(&mut self, carrier: usize) {
        let Some(placement) = self.try_body(carrier) else {
            return;
        };
        if placement.is_robot || placement.kept_car.is_some() {
            return;
        }
        let (record, person) = (placement.record, placement.sys_name.clone());
        let level = self.level.name.clone();
        let id = vehicle_memory::with(|memory| memory.register(&level, record, &person));
        self.body_mut(carrier).kept_car = Some(id);
    }

    /// Гибель машины из памяти: дома её дальше ведёт счётчик убитых, вдали дом её больше не
    /// ставит.
    pub(in crate::level::scene) fn note_kept_car_destroyed(&self, id: u32, record: usize) {
        let level = self.level.name.clone();
        vehicle_memory::with(|memory| memory.destroyed(id, &level, record));
    }

    /// Приехавшие внутри машины бойцы скрыты, как после посадки (`sub_548450(0)` у
    /// [`Self::park_figure`]); расстановка нарисовала их фигуры наравне с пешими. Тот же шаг
    /// чинит загрузку сейва с бойцом в машине.
    pub(in crate::level::scene) fn park_seated_passengers(&mut self) {
        let seated: Vec<usize> = self
            .world
            .entities
            .walk(
                registry::KIND_PEOPLE,
                registry::ANY_TEAM,
                registry::PLACE_IN_CARRIER,
            )
            .filter(|(_, entry)| entry.payload().carrier().is_some())
            .map(|(number, _)| number)
            .collect();
        for passenger in seated {
            if self.drawn_body(passenger).is_some() {
                self.park_figure(passenger);
            }
        }
    }

    /// Сейв сборки до памяти машин: та сборка ставила увезённой машине сторону отряда навсегда, и
    /// пустая машина вне участка запирала отряд на карте (проход ④ выхода, [`Self::party_joint_masks`]).
    /// Признак ошибки — машина (не робот) стороны отряда без единого человека внутри: у оригинала
    /// опустевший носитель всегда возвращается «ничьим» (слот 5, `{ДИЗ 0x5814E6..0x5814FA}`), а
    /// взламываются только роботы. Такой машине возвращается «ничья» сторона.
    pub(in crate::level::scene) fn repair_squad_cars_of_old_saves(&mut self) {
        let stuck: Vec<usize> = self
            .world
            .entities
            .walk(
                registry::KIND_VEHICLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .filter(|(_, entry)| {
                let body = entry.payload();
                !body.placement().is_robot
                    && body.player_aboard == 0
                    && body.crew_count() == 0
                    && entry.word().team() == registry::TEAM_PLAYER_SQUAD
            })
            .map(|(number, _)| number)
            .collect();
        for number in stuck {
            self.world
                .entities
                .clear_word_bits(number, u32::from(registry::TEAM_PLAYER_SQUAD));
            self.world
                .entities
                .set_word_bits(number, u32::from(registry::TEAM_CREATED));
            eprintln!(
                "kdrport saves: машина #{number} {} стояла пустой на стороне отряда (ошибка прежней сборки) -- снова ничья",
                self.body(number).sys_name
            );
        }
    }
}
