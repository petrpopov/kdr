//! {РЕШ YOLO} Память машин, на которых ездил отряд: где машина сейчас и откуда она родом.
//!
//! # Зачем
//!
//! У оригинала машина живёт одну карту: заход сносит технику (`{ДИЗ 0x5107C0}`), а при возврате
//! таблица расстановки ставит её заново (счётчик убитых `crate::logic::kills` не тронут). Порт
//! умеет то, чего у оригинала нет: везти машину с отрядом ([`crate::logic::transport_carry`]) и
//! оставлять брошенную там, где её бросили (YOLO `port.yolo.keep_vehicles`). Обоим нужна общая
//! память на всю партию:
//!
//! * **дом** машины — карта и строка таблицы расстановки (`record`), откуда она родом. Пока машина
//!   в памяти, дом её второй раз не ставит («подавление»), иначе уехавшая машина появилась бы дома
//!   снова, а брошенная — дважды;
//! * **состояние**: едет с отрядом, стоит на карте (клетка, курс, здоровье) или уничтожена.
//!
//! Без галки «сохранять машину» брошенная машина из памяти уходит: дом снова ставит её по таблице,
//! как у оригинала. Строки без номера (`record == 0`: скрипт, отряд) дом не подавляет — их не по
//! чему узнать.
//!
//! Память — часть партии: сейв несёт её куском `vehicles` ([`crate::logic::saves::SaveData`]),
//! новая игра стирает.

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// Где машина стоит, когда её бросили.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parked {
    /// Карта (нижний регистр).
    pub level: String,
    pub hex: usize,
    pub facing_degrees: f32,
    /// Остаток здоровья; `None` — у тела не было счётчика.
    pub health: Option<i32>,
}

/// Что сейчас с машиной.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CarState {
    /// Едет с отрядом (лежит в реестре вместе с бойцами).
    WithSquad,
    /// Брошена на карте и ждёт возвращения отряда.
    Parked(Parked),
    /// Уничтожена вдали от дома: дом её больше не ставит.
    Destroyed,
}

/// Одна машина.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Car {
    /// Карта, чья таблица расстановки её поставила (нижний регистр).
    pub home_level: String,
    /// Номер строки той таблицы; `0` — не из таблицы.
    pub home_record: usize,
    /// `sys_name` строки `tech.txt`.
    pub person: String,
    pub state: CarState,
}

/// Память партии.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub next_id: u32,
    pub cars: BTreeMap<u32, Car>,
}

thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::new(Memory::default());
}

/// Работа с памятью партии.
pub fn with<R>(body: impl FnOnce(&mut Memory) -> R) -> R {
    MEMORY.with(|cell| body(&mut cell.borrow_mut()))
}

impl Memory {
    /// Завести машину, в которую впервые сел боец: номер идёт на тело
    /// ([`crate::logic::placement::PopulationPlacement::kept_car`]).
    pub fn register(&mut self, level: &str, record: usize, person: &str) -> u32 {
        self.next_id += 1;
        let id = self.next_id;
        self.cars.insert(
            id,
            Car {
                home_level: level.to_ascii_lowercase(),
                home_record: record,
                person: person.to_owned(),
                state: CarState::WithSquad,
            },
        );
        id
    }

    /// Отряд уехал, машина едет с ним.
    pub fn carried(&mut self, id: u32) {
        if let Some(car) = self.cars.get_mut(&id) {
            car.state = CarState::WithSquad;
        }
    }

    /// Отряд уехал без машины: с галкой «сохранять» она ждёт на месте, без неё — забыта (дом
    /// поставит её снова, как у оригинала).
    pub fn left_behind(&mut self, id: u32, parked: Parked, keep: bool) {
        if keep {
            if let Some(car) = self.cars.get_mut(&id) {
                car.state = CarState::Parked(parked);
            }
        } else {
            self.cars.remove(&id);
        }
    }

    /// Машину некуда поставить (на новой карте нет места под след): забыта.
    pub fn forget(&mut self, id: u32) {
        self.cars.remove(&id);
    }

    /// Машина уничтожена на карте `level`, где её строка — `record`. Дома с настоящим номером
    /// строки дальше работает счётчик убитых (запись не нужна); вдали от дома счётчик не знает
    /// о ней, и дом подавляется навсегда.
    pub fn destroyed(&mut self, id: u32, level: &str, record: usize) {
        let Some(car) = self.cars.get_mut(&id) else {
            return;
        };
        if record != 0 && car.home_record == record && car.home_level == level.to_ascii_lowercase()
        {
            self.cars.remove(&id);
        } else {
            car.state = CarState::Destroyed;
        }
    }

    /// Сколько тел каждой строки `(sys_name, record)` таблица карты `level` ставить НЕ должна.
    #[must_use]
    pub fn suppressed_on(&self, level: &str) -> BTreeMap<(String, usize), u32> {
        let level = level.to_ascii_lowercase();
        let mut out: BTreeMap<(String, usize), u32> = BTreeMap::new();
        for car in self.cars.values() {
            if car.home_level == level && car.home_record != 0 {
                *out.entry((car.person.clone(), car.home_record))
                    .or_default() += 1;
            }
        }
        out
    }

    /// Машины, брошенные на карте `level`, по возрастанию номера.
    #[must_use]
    pub fn parked_on(&self, level: &str) -> Vec<(u32, Car, Parked)> {
        let level = level.to_ascii_lowercase();
        self.cars
            .iter()
            .filter_map(|(&id, car)| match &car.state {
                CarState::Parked(parked) if parked.level == level => {
                    Some((id, car.clone(), parked.clone()))
                }
                _ => None,
            })
            .collect()
    }

    /// Номер строки, под которым машина `id` живёт на карте `level`: дома — её строка, вдали —
    /// `0` (чужой номер обманул бы счётчик убитых этой карты).
    #[must_use]
    pub fn record_on(&self, id: u32, level: &str) -> usize {
        self.cars
            .get(&id)
            .filter(|car| car.home_level == level.to_ascii_lowercase())
            .map_or(0, |car| car.home_record)
    }
}

/// Новая игра: память пуста.
pub fn reset_for_new_game() {
    with(|memory| *memory = Memory::default());
}

/// Снимок для сейва.
#[must_use]
pub fn snapshot() -> Memory {
    with(|memory| memory.clone())
}

/// Загрузка сейва: память целиком из файла; файл без куска — пустая.
pub fn apply(saved: Option<&Memory>) {
    with(|memory| *memory = saved.cloned().unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parked(level: &str, hex: usize) -> Parked {
        Parked {
            level: level.to_owned(),
            hex,
            facing_degrees: 90.0,
            health: Some(40),
        }
    }

    #[test]
    fn a_carried_car_keeps_its_home_from_spawning_it_again() {
        let mut memory = Memory::default();
        let id = memory.register("Redhot", 53, "car_01");
        memory.carried(id);
        assert_eq!(
            memory.suppressed_on("redhot"),
            BTreeMap::from([(("car_01".to_owned(), 53), 1)])
        );
        assert!(memory.suppressed_on("h_house").is_empty());
    }

    #[test]
    fn without_the_keep_option_an_abandoned_car_is_forgotten() {
        let mut memory = Memory::default();
        let id = memory.register("redhot", 53, "car_01");
        memory.left_behind(id, parked("h_house", 7), false);
        assert!(memory.cars.is_empty());
        assert!(memory.suppressed_on("redhot").is_empty());
        assert!(memory.parked_on("h_house").is_empty());
    }

    #[test]
    fn with_the_keep_option_an_abandoned_car_waits_where_it_was_left() {
        let mut memory = Memory::default();
        let id = memory.register("redhot", 53, "car_01");
        memory.left_behind(id, parked("h_house", 7), true);
        let waiting = memory.parked_on("H_HOUSE");
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].2.hex, 7);
        // Дом всё ещё не ставит её второй раз.
        assert_eq!(memory.suppressed_on("redhot").len(), 1);
        // На чужой карте — без номера строки.
        assert_eq!(memory.record_on(id, "h_house"), 0);
        assert_eq!(memory.record_on(id, "redhot"), 53);
    }

    #[test]
    fn a_car_destroyed_at_home_is_left_to_the_kill_counter() {
        let mut memory = Memory::default();
        let id = memory.register("redhot", 53, "car_01");
        memory.destroyed(id, "redhot", 53);
        // Дом её больше не подавляет (дальше решает счётчик убитых), и нигде она не ждёт.
        assert!(memory.suppressed_on("redhot").is_empty());
        assert!(memory.parked_on("redhot").is_empty());
        assert_eq!(memory.record_on(id, "redhot"), 0, "машины в памяти нет");
    }

    #[test]
    fn a_car_destroyed_abroad_never_comes_back_home() {
        let mut memory = Memory::default();
        let id = memory.register("redhot", 53, "car_01");
        memory.destroyed(id, "h_house", 0);
        assert_eq!(memory.cars[&id].state, CarState::Destroyed);
        assert_eq!(memory.suppressed_on("redhot").len(), 1);
    }

    #[test]
    fn rows_without_a_number_are_never_suppressed() {
        let mut memory = Memory::default();
        memory.register("redhot", 0, "car_01");
        assert!(memory.suppressed_on("redhot").is_empty());
    }
}
