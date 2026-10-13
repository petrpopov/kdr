//! Мир: автобусы КДР 1.8 на маршрутах `LVLSPL` — швы [`crate::logic::ai_bus::BusWorld`] со стороны
//! сцены и размещение конструктора `BusNode`.
//!
//! Маршрут тела — `bus(<имя>)` его строки `ai.txt` (метка расстановки, а не `people`): на
//! `china_town` 1.8 оба автобуса — `city_bus_02`, но метки `china_train1`/`china_train2` дают
//! `bus(train01)`/`bus(train02)` `{ДАН upd1_04/scripts/spawn/china_town.txt, ai.txt}`; `game.exe`
//! различает их тем же путём — имя маршрута лежит в объекте `SimpleBusRoute` узла (`+24`), который
//! фабрика строит по строке `ai.txt` (`sub_5526E0`). На ремастере у уровня маршрутов нет
//! (`LevelData::bus_routes` пуст), каждый шов отвечает как до 1.8.

use crate::level::scene::*;
use crate::logic::ai_bus::{BusRoute, RouteXY};

/// Сколько раз размещение конструктора тянет жребий клетки. Оригинал тянет, пока клетка не
/// освободится (`sub_50F590`, `while (1)` без выхода) — граница своя, чтобы занятый маршрут не
/// повесил загрузку.
const PLACEMENT_DRAWS: usize = 64;

impl GameScene {
    /// Куски маршрута тела: его `bus(<имя>)` → карта уровня `+2180`. `None` — не автобус или у
    /// уровня такого пути нет (ремастер).
    pub(in crate::level::scene) fn bus_route_of(&self, body: usize) -> Option<BusRoute<'_>> {
        let placement = self.try_body(body)?;
        let ai_table::Behaviour::Bus(name) = &placement.behaviour else {
            return None;
        };
        self.level
            .bus_routes
            .get(name)
            .map(|chunks| BusRoute::new(chunks))
    }

    pub(in crate::level::scene) fn route_xy_of_hex(&self, hex: usize) -> Option<RouteXY> {
        let (x, y) = self.world.grid.as_ref()?.coords(hex)?;
        Some((i32::try_from(x).ok()?, i32::try_from(y).ok()?))
    }

    pub(in crate::level::scene) fn hex_of_route_xy(&self, (x, y): RouteXY) -> Option<usize> {
        self.world
            .grid
            .as_ref()?
            .index(usize::try_from(x).ok()?, usize::try_from(y).ok()?)
    }

    /// Свободен ли габарит `body`, поставленного на `hex`, от ВСЕХ других тел на карте. Это вопрос
    /// и въезда (`sub_50F270`: `CollectHexesFunctor` по габариту на клетке входа), и размещения
    /// конструктора (`sub_50F590`), и `sub_5977D0` (на своём габарите — только я: `sub_59C750(x)
    /// == +20`, номер самого автобуса).
    pub(in crate::level::scene) fn bus_footprint_free(&self, body: usize, hex: usize) -> bool {
        let Some(grid) = self.world.grid.as_ref() else {
            return false;
        };
        let Some(placement) = self.try_body(body) else {
            return false;
        };
        let Some((x, y)) = grid.coords(hex) else {
            return false;
        };
        let cells: Vec<usize> = if placement.footprint_rings == 0 {
            vec![hex]
        } else {
            crate::logic::hex::footprint(x, y, placement.footprint_rings)
                .into_iter()
                .filter_map(|(cx, cy)| grid.index(cx, cy))
                .collect()
        };
        let me = u32::try_from(body).ok();
        // Габариты других тел целиком (занятость — первым писателем на клетку; автобус сам себя
        // в ней не встречает, если снят с карты).
        let mut occupied = vec![false; grid.hexes.len()];
        for (other, other_placement) in self.bodies_on_map() {
            if Some(other as u32) == me || other_placement.is_gone() {
                continue;
            }
            if self
                .world
                .entities
                .payload(other)
                .is_some_and(|other_body| other_body.off_map)
            {
                continue;
            }
            for cell in Self::footprint_hexes(grid, other_placement) {
                if let Some(slot) = occupied.get_mut(cell) {
                    *slot = true;
                }
            }
        }
        cells
            .iter()
            .all(|&cell| !occupied.get(cell).copied().unwrap_or(true))
    }

    /// `sub_597C10` / `game.exe` `sub_50F4B0`: снять автобус с карты — с сетки (`sub_574EA0`) и с
    /// глаз (`+8` графа = 0, слот 64 графа). Узел ИИ остаётся.
    pub(in crate::level::scene) fn take_bus_off_map(&mut self, body: usize) {
        let Some(record) = self.world.entities.payload_mut(body) else {
            return;
        };
        if record.off_map {
            return;
        }
        record.off_map = true;
        self.park_figure(body);
        eprintln!(
            "kdr level {}: bus #{body} leaves the map (route terminus)",
            self.level.name
        );
    }

    /// Хвост въезда (`sub_50F270`) и размещения (`sub_50F590`): `sub_5634D0` ставит тело на клетку
    /// с курсом на следующую клетку маршрута (`sub_517130`, третье слово ответа), затем менеджеры
    /// и сетка снова видят его (`sub_574DC0`).
    pub(in crate::level::scene) fn put_bus_on_hex(
        &mut self,
        body: usize,
        hex: usize,
        toward: Option<usize>,
    ) {
        let heading = self.world.grid.as_ref().and_then(|grid| {
            let here = grid.hexes.get(hex)?.center;
            let next = grid.hexes.get(toward?)?.center;
            let delta = glam::Vec2::new(next[0] - here[0], next[1] - here[1]);
            (delta.length_squared() > f32::EPSILON).then(|| facing::facing_from_heading(delta))
        });
        self.place_body_on_hex(body, hex);
        if let Some(heading) = heading {
            if let Some(placement) = self.try_body_mut(body) {
                placement.facing_degrees = heading.to_degrees();
            }
        }
        let was_off = self
            .world
            .entities
            .payload_mut(body)
            .is_some_and(|record| std::mem::replace(&mut record.off_map, false));
        if was_off {
            self.unpark_figure(body);
        }
    }

    /// Размещение конструктора `BusNode` (kdgame `sub_596BD0`: `0x596C6B call 0x597C10`,
    /// `0x596C72 call 0x59A280`; `game.exe` `sub_50E7A0` → `sub_50F4B0`, `sub_50F590`): снять
    /// автобус с карты и поставить в СЛУЧАЙНУЮ клетку маршрута (слот 4 с `0`, `0x50F5B0 push 0`),
    /// перетягивая жребий, пока габарит не свободен. У оригинала конструктор узла идёт при
    /// постройке ИИ уровня; у порта узел ленивый (`BusNode::constructed`), поэтому размещение —
    /// здесь, на входе в уровень. Без маршрута (ремастер) — ничего.
    pub(in crate::level::scene) fn place_buses_on_routes(&mut self) {
        let buses: Vec<usize> = self
            .bodies()
            .filter(|(_, placement)| matches!(placement.behaviour, ai_table::Behaviour::Bus(_)))
            .map(|(index, _)| index)
            .collect();
        for body in buses {
            if self.bus_route_of(body).is_none() {
                continue;
            }
            self.take_bus_off_map(body);
            let mut placed = false;
            for _ in 0..PLACEMENT_DRAWS {
                let draw = (self.world.rng.next_f32(), self.world.rng.next_f32());
                let Some((cell, next)) = self
                    .bus_route_of(body)
                    .and_then(|route| route.entry(Some(draw)))
                else {
                    break;
                };
                let Some(hex) = self.hex_of_route_xy(cell) else {
                    continue;
                };
                if !self.bus_footprint_free(body, hex) {
                    continue;
                }
                let toward = next.and_then(|xy| self.hex_of_route_xy(xy));
                self.put_bus_on_hex(body, hex, toward);
                eprintln!(
                    "kdr level {}: bus #{body} placed on its route at {cell:?} (hex {hex})",
                    self.level.name
                );
                placed = true;
                break;
            }
            if !placed {
                // Своё: вернуть, где поставила расстановка (оригинал тянул бы жребий вечно).
                let hex = self.body(body).hex;
                self.put_bus_on_hex(body, hex, None);
                eprintln!(
                    "kdr level {}: bus #{body}: no free cell on its route -- left at hex {hex}",
                    self.level.name
                );
            }
        }
    }
}
