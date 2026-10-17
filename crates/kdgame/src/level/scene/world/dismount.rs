//! {РЕШ YOLO «Безоружная техника высаживает водителя», `port.yolo.disarmed_driver`} Машина ИИ,
//! расстрелявшая весь боезапас, высаживает водителя и больше не стреляет. Правило «кто водитель» —
//! [`crate::logic::dismount`]; здесь — проверки сцены, место высадки и постановка тела.

use crate::level::scene::*;

impl GameScene {
    /// Ответ [`crate::logic::ai_turn::AiWorld::disarmed_machine_stands_down`]: `true` — из машины `body` водитель вышел (сейчас или раньше), она сдаёт ход.
    /// Без галки, с патронами, у уничтоженной машины, у машины без водителя по данным и когда водителю некуда встать — `false`: ход как у оригинала.
    pub(in crate::level::scene) fn disarmed_machine_stands_down(&mut self, body: usize) -> bool {
        if !crate::core::yolo::flag(crate::core::config::DISARMED_DRIVER_KEY) {
            return false;
        }
        if self.is_gone(body) || self.try_body(body).is_none_or(|placement| !placement.is_vehicle)
        {
            return false;
        }
        // Пустой боезапас — тот же счёт, что отказывает выстрелу (`sub_5283B0` код `1`): у машины один ствол, его остаток и есть «все патроны». Машина без оружия (`None`) не в счёт.
        if !self.machine_ammo_of(body).is_some_and(|ammo| ammo <= 0) {
            return false;
        }
        if self.inflight.dismounted.contains(&body) {
            return true;
        }
        if self.inflight.no_driver.contains(&body) {
            return false;
        }
        match self.dismount_driver(body) {
            DismountOutcome::Seated(driver) => {
                self.inflight.dismounted.insert(body);
                eprintln!(
                    "kdr level {}: YOLO disarmed_driver -- machine #{body} is out of ammunition, its driver #{driver} gets out; the machine no longer fires",
                    self.level.name
                );
                true
            }
            DismountOutcome::NoDriver(reason) => {
                self.inflight.no_driver.insert(body);
                eprintln!(
                    "kdr level {}: YOLO disarmed_driver -- machine #{body} is out of ammunition but has no driver: {reason}",
                    self.level.name
                );
                false
            }
            DismountOutcome::NoRoom => {
                eprintln!(
                    "kdr level {}: YOLO disarmed_driver -- machine #{body} is out of ammunition, no free cell around it for the driver; trying again next turn",
                    self.level.name
                );
                false
            }
        }
    }

    /// Высадить водителя машины `machine`: строка по правилу данных, свободная проходимая клетка у её габарита, скриптовая расстановка одной строки, перестановка на клетку.
    fn dismount_driver(&mut self, machine: usize) -> DismountOutcome {
        let Some(placement) = self.try_body(machine) else {
            return DismountOutcome::NoRoom;
        };
        let (subteam, behaviour, capacity, team, hex, rings, spawn_zone) = (
            placement.subteam.clone(),
            placement.behaviour.clone(),
            placement.carrier_capacity,
            placement.team.clone(),
            placement.hex,
            placement.footprint_rings,
            placement.spawn_zone.clone(),
        );
        let row = match self.driver_row_for(&crate::logic::dismount::Machine {
            behaviour: &behaviour,
            subteam: &subteam,
            capacity,
            team: &team,
        }) {
            Ok(row) => row,
            Err(reason) => return DismountOutcome::NoDriver(reason),
        };
        // Клетка — из круга вокруг габарита машины, тот же отбор, что у высадки экипажа (`sub_55C0D0`): свободная, с проходимым ребром от габарита.
        let occupied: Vec<bool> = self
            .occupancy_by_hex()
            .iter()
            .map(Option::is_some)
            .collect();
        let Some(grid) = self.world.grid.as_ref() else {
            return DismountOutcome::NoRoom;
        };
        let cells = crate::logic::carrier::drop_cells(grid, &occupied, hex, rings);
        // Зона строки нужна только расстановке (тело потом встаёт на свою клетку): зона машины, иначе любая зона карты.
        let mut zones: Vec<String> = Vec::new();
        for zone in std::iter::once(spawn_zone).chain(
            grid.properties
                .iter()
                .map(|property| property.region_name.clone()),
        ) {
            if !zone.is_empty() && !zones.contains(&zone) {
                zones.push(zone);
            }
        }
        if cells.is_empty() {
            return DismountOutcome::NoRoom;
        }
        let pick = self
            .world
            .rng
            .next_below(u32::try_from(cells.len()).unwrap_or(1)) as usize;
        let cell = cells[pick.min(cells.len() - 1)];
        for zone in zones {
            let mut row = row.clone();
            row.zone = zone;
            let before: std::collections::BTreeSet<usize> = self.body_numbers().collect();
            if self.script_spawn_pass(&row.people.clone(), std::slice::from_ref(&row), true) == 0 {
                continue;
            }
            let Some(driver) = self.body_numbers().find(|number| !before.contains(number)) else {
                continue;
            };
            self.place_body_on_hex(driver, cell);
            self.overlay.invalidate();
            self.cursor.pick_dirty = true;
            return DismountOutcome::Seated(driver);
        }
        DismountOutcome::NoRoom
    }

    /// Строка спавна водителя по правилу данных ([`crate::logic::dismount::driver_row`]): таблицы `ai.txt` и `people.txt`, таблица карты, при нужде — таблицы всех карт.
    fn driver_row_for(
        &self,
        machine: &crate::logic::dismount::Machine<'_>,
    ) -> Result<crate::logic::spawn::SpawnEntry, crate::logic::dismount::NoDriver> {
        let assets = &self.level.assets;
        let ai = assets
            .read_bytes(AI_TABLE_LOGICAL_PATH)
            .and_then(|bytes| ai_table::AiTable::parse(&bytes).ok())
            .unwrap_or_default();
        let people = PeopleTables::load(assets).ok();
        let role_of = |sys_name: &str| {
            people
                .as_ref()
                .and_then(|tables| tables.people.get(sys_name))
                .map(|person| person.role)
        };
        let level = load_spawn_table(assets, &self.level.name)
            .map(|table| table.entries)
            .unwrap_or_default();
        // Таблицы всех карт читаются, только если на этой карте бойца подкоманды нет.
        match crate::logic::dismount::driver_row(machine, &ai, role_of, &level, []) {
            Err(crate::logic::dismount::NoDriver::NoFighterRow { .. }) => {}
            answer => return answer,
        }
        let others: Vec<crate::logic::spawn::SpawnEntry> = assets
            .list_directory("Scripts/Spawn")
            .into_iter()
            .filter_map(|path| {
                let level = path
                    .rsplit('/')
                    .next()?
                    .strip_suffix(".txt")?
                    .to_owned();
                let bytes = assets.read_bytes(&path)?;
                crate::logic::spawn::SpawnTable::parse(&level, &bytes).ok()
            })
            .flat_map(|table| table.entries)
            .collect();
        crate::logic::dismount::driver_row(machine, &ai, role_of, &level, others.iter())
    }
}

/// Чем кончилась попытка высадки.
enum DismountOutcome {
    Seated(usize),
    NoDriver(crate::logic::dismount::NoDriver),
    NoRoom,
}
