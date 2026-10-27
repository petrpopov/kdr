//! YOLO «Открывать двери по пути» (`port.yolo.open_doors_on_way`) {ОТСТ решение порта}: у оригинала
//! объект за закрытой дверью недостижим — подход `sub_568640` не находит клетку (`sub_55C9E0`), и
//! клик кончается `gf_out_of_rng`. С галкой боец сам идёт к первой закрытой двери на пути, открывает
//! её ОБЫЧНЫМ использованием (тот же подход и слот 2 `sub_567E20`, что у клика по двери: гейт ключа
//! и мудрости `sub_566F50`, расход ключа, строки, звук, опыт), ждёт, пока створка доедет, и идёт
//! дальше, пока не дойдёт до объекта и не откроет его.
//!
//! План шага ([`GameScene::door_chain_step`]) — на копии сетки, где двери открыты так же, как их
//! открыл бы `sub_437170` ([`doors::write_edges`]):
//! 1. открыты только двери, которые этот боец откроет сейчас ([`GameScene::actor_can_open_door`]) —
//!    цель достижима, значит, идём по этому пути;
//! 2. иначе открыты все закрытые двери с `use` — путь к цели есть, но на нём дверь, которую боец не
//!    откроет: идём по этому пути до первой такой двери, пробуем её (игрок видит обычный отказ:
//!    «нужен ключ», «не хватает интеллекта») и встаём — вариант владельца «до первой двери, которую
//!    открыть уже не может»;
//! 3. пути нет и так — прежний отказ.
//!
//! Шаг всегда один: ближайшая закрытая дверь на маршруте. После неё план строится заново с нового
//! места, поэтому чужие изменения мира (кто-то встал в проём, дверь закрыл скрипт) учитываются.
//! Цепочка кончается, если дверь не открылась, боец не дошёл (в бою — кончились ОД, как у обычной
//! ходьбы), выделение ушло на другого или следующий шаг снова упирается в ту же дверь.

use crate::level::scene::*;
use crate::logic::doors::write_edges;
use std::collections::HashMap;

/// Цепочка между дверями: дверь `last_door` открылась, боец `actor` идёт дальше к `target`, как только
/// ввод игрока снова свободен ([`GameScene::pump_door_chain`]).
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct DoorChain {
    /// Индекс бойца в реестре тел.
    pub(in crate::level::scene) actor: usize,
    /// Имя объекта, ради которого цепочка начата.
    pub(in crate::level::scene) target: String,
    /// Последняя открытая дверь: если план снова ведёт в неё, цепочка встаёт, а не крутится.
    pub(in crate::level::scene) last_door: String,
}

/// Следующий шаг цепочки.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::level::scene) enum DoorStep {
    /// Цель достижима и без дверей: обычный подход к ней в клетку `goal`.
    Target { goal: usize },
    /// Ближайшая закрытая дверь `name` на маршруте; подойти в клетку `goal` перед ней.
    Door { name: String, goal: usize },
}

impl GameScene {
    /// Закрытые двери, которые игрок может хотя бы попробовать открыть щелчком: в реестре проходимости, не открыты и не выбиты, с `use` ([`doors::Doors::is_usable`]), не мебель (контейнер открывается окном, проход не меняет) и не лифт. Ключ — клетка, значение — имя двери.
    fn closed_usable_door_cells(&self) -> HashMap<(usize, usize), String> {
        let doors = &self.objects.doors;
        let level_objects = &self.objects.level;
        let mut cells = HashMap::new();
        for name in doors.cells().names() {
            let Some(door) = doors.get(name) else {
                continue;
            };
            if door.open || door.forced {
                continue;
            }
            let use_label = level_objects
                .by_name(name)
                .find_map(|object| object.use_label.as_deref());
            if !doors.is_usable(name, use_label)
                || level_objects.opens_as_furniture(name)
                || self.objects.lifts.contains_key(&name.to_ascii_lowercase())
            {
                continue;
            }
            for &cell in doors.cells().cells(name) {
                cells.entry(cell).or_insert_with(|| name.to_owned());
            }
        }
        cells
    }

    /// Откроет ли боец `actor` дверь `name` обычным щелчком прямо сейчас: те же условия, что у [`Self::apply_object_use`] — дверь не из списка скриптовых (`sscene_obj.txt`, `sub_56CD00`: там открывает сцена, а не гейт), не едет, и гейт `sub_566F50` пропускает ([`Self::use_verdict`]: уже открывали, есть ключ `usekey` или мудрость выше `usewisdom`).
    #[must_use]
    pub(in crate::level::scene) fn actor_can_open_door(&self, actor: usize, name: &str) -> bool {
        if self.scripted_use(name) || self.objects.doors.moving(name, self.world.clock_seconds) {
            return false;
        }
        let Some(body) = Self::body_of(&self.world.entities, actor) else {
            return false;
        };
        let wisdom = crate::logic::hack::wisdom_eff(body.wisdom, body.wisdom_bonus);
        Self::use_verdict(&self.objects.doors, &self.objects.level, body, wisdom, name)
            .0
            .opens()
    }

    /// Копия сетки, где открыты двери, для которых `open_it` отвечает «да», — рёбра пишет тот же [`write_edges`], что настоящее открытие.
    fn grid_with_doors_open(
        &self,
        doors: &HashMap<(usize, usize), String>,
        open_it: impl Fn(&str) -> bool,
    ) -> Option<SealedGrid> {
        let mut grid = self.world.sealed_grid.clone()?;
        let mut names: Vec<&String> = doors.values().collect();
        names.sort();
        names.dedup();
        for name in names {
            if open_it(name) {
                write_edges(
                    grid.door_edges_mut(),
                    self.objects.doors.cells().cells(name),
                    true,
                );
            }
        }
        Some(grid)
    }

    /// Маршрут от бойца к объекту по сетке `grid`: подход [`Self::object_use_goal_on`] и спуск волны, как у клика.
    fn route_on(&self, grid: &SealedGrid, actor_hex: usize, target: &str) -> Option<Vec<usize>> {
        let goal = self.object_use_goal_on(grid, actor_hex, target)?;
        let occupancy = self.occupancy_by_hex();
        PassField::compute(grid, actor_hex, occupant_lookup(&occupancy)).path_to(grid, goal)
    }

    /// Следующий шаг цепочки бойца `actor` к объекту `target` (план — в доке модуля). `None` — цели нет и сквозь все двери.
    #[must_use]
    pub(in crate::level::scene) fn door_chain_step(
        &self,
        actor: usize,
        target: &str,
    ) -> Option<DoorStep> {
        let actor_hex = self.try_body(actor)?.hex;
        if let Some(goal) = self.object_use_goal(actor_hex, target) {
            return Some(DoorStep::Target { goal });
        }
        let doors = self.closed_usable_door_cells();
        if doors.is_empty() {
            return None;
        }
        let openable =
            self.grid_with_doors_open(&doors, |name| self.actor_can_open_door(actor, name))?;
        let route = match self.route_on(&openable, actor_hex, target) {
            Some(route) => route,
            None => {
                let all = self.grid_with_doors_open(&doors, |_| true)?;
                self.route_on(&all, actor_hex, target)?
            }
        };
        let sealed = self.world.sealed_grid.as_ref()?;
        let mut before = actor_hex;
        for &hex in &route {
            if let Some(name) = sealed.coords(hex).and_then(|cell| doors.get(&cell)) {
                return Some(DoorStep::Door {
                    name: name.clone(),
                    goal: before,
                });
            }
            before = hex;
        }
        // Маршрут без закрытых дверей при недостижимой цели — расхождение занятости, не дверь: идти некуда.
        None
    }

    /// Начать цепочку с клика по объекту `target`, недостижимому обычным подходом. `false` — пути нет и сквозь двери (вызывающий отвечает прежним `gf_out_of_rng`).
    pub(in crate::level::scene) fn start_door_chain(&mut self, actor: usize, target: &str) -> bool {
        match self.door_chain_step(actor, target) {
            Some(DoorStep::Door { name, goal }) => {
                eprintln!(
                    "kdrport level {}: {target:?} lies behind the closed door {name:?} -- body \
                     #{actor} goes to open it first (YOLO open_doors_on_way)",
                    self.level.name
                );
                self.approach_and_use_object(actor, &name, goal, None, Some(target.to_owned()));
                true
            }
            Some(DoorStep::Target { goal }) => {
                self.approach_and_use_object(actor, target, goal, None, None);
                true
            }
            None => false,
        }
    }

    /// Итог использования двери в цепочке: открылась — цепочка ждёт свободного ввода и идёт дальше ([`Self::pump_door_chain`]); не открылась (отказ гейта, скриптовая дверь, не дошёл) — цепочка кончается здесь.
    pub(in crate::level::scene) fn arm_door_chain(
        &mut self,
        actor: usize,
        door: &str,
        target: String,
        landed: bool,
    ) {
        if landed && self.objects.doors.is_passed_through(door) {
            self.approaches.door_chain = Some(DoorChain {
                actor,
                target,
                last_door: door.to_owned(),
            });
        } else {
            eprintln!(
                "kdrport level {}: the door {door:?} on the way to {target:?} stays shut -- body \
                 #{actor} stops here (YOLO open_doors_on_way)",
                self.level.name
            );
        }
    }

    /// Кадр цепочки: дверь доехала и ввод игрока свободен (ходьба, створка, чужой ход, очередь актов — [`Self::player_input_locked`], [`Self::game_form_held_by_script`]) — следующий шаг. Боец уже не выделен — цепочка снимается: слот 2 оригинала читает выделенного.
    pub(in crate::level::scene) fn pump_door_chain(&mut self) {
        if self.approaches.door_chain.is_none()
            || self.player_input_locked()
            || self.game_form_held_by_script()
            || self.approaches.object.is_some()
        {
            return;
        }
        let Some(chain) = self.approaches.door_chain.take() else {
            return;
        };
        if self.world.selected != Some(chain.actor) {
            return;
        }
        match self.door_chain_step(chain.actor, &chain.target) {
            Some(DoorStep::Door { name, .. }) if name == chain.last_door => {
                eprintln!(
                    "kdrport level {}: the way to {:?} leads into {name:?} again -- the chain stops",
                    self.level.name, chain.target
                );
            }
            Some(DoorStep::Door { name, goal }) => {
                self.approach_and_use_object(chain.actor, &name, goal, None, Some(chain.target));
            }
            Some(DoorStep::Target { goal }) => {
                self.approach_and_use_object(chain.actor, &chain.target, goal, None, None);
            }
            None => {
                eprintln!(
                    "kdrport level {}: {:?} is out of reach even past the doors -- the chain stops",
                    self.level.name, chain.target
                );
                self.post_str_res("gf_out_of_rng");
            }
        }
    }
}
