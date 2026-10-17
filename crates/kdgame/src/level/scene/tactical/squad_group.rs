//! Тактика: YOLO «группа отряда» (`port.yolo.squad_group`): выделение нескольких бойцов, групповой приказ идти, групповые стойки.
//!
//! {ВЫВ решение порта} У оригинала игрок выделяет одно тело (`GameForm+0x30`); групповая ходьба `PoL::MultiMoveActivity` (`sub_5ADBC0`) есть только у скриптов. Функция живёт за галкой и общим YOLO; выключено — ни одна клавиша сюда не ведёт.

use crate::level::scene::*;
use crate::logic::group_cells;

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
                    "kdr level {}: squad group = {:?} (YOLO squad_group)",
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
            return;
        }
        if wanted.len() == 1 && self.world.group.is_empty() {
            self.select_squad_slot(slot);
            return;
        }
        self.set_squad_group(&wanted);
    }

    /// Раз в кадр: выбывшие (погибли, ушли с карты, сели в носитель, перестали быть отрядом) уходят из группы; остался один — обычный выбор; сценарий ведёт игру — группа снимается.
    pub(in crate::level::scene) fn prune_squad_group(&mut self) {
        if self.world.group.is_empty() {
            return;
        }
        if self.script_leads_the_game() {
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

    /// Групповой приказ к `target`: клетки раздаёт [`group_cells::assign_group_cells`] (по пути от точки, занятые чужими не выдаются, клетки группы свободны), каждый идёт своим [`Self::order_player_move_ignoring`]. Камера следит за ведущим (первым пошедшим). `true` — пошёл хоть один.
    pub(in crate::level::scene) fn order_group_to_hex(&mut self, target: usize) -> bool {
        if self.world.group.is_empty() || self.group_order_locked() {
            eprintln!(
                "kdr level {}: group order to hex {target} REFUSED (group={:?}, locked={})",
                self.level.name,
                self.world.group,
                self.group_order_locked()
            );
            return false;
        }
        let Some(sealed) = self.world.sealed_grid.as_ref() else {
            return false;
        };
        let members = self.world.group.clone();
        let is_member = |owner: Option<u32>| {
            owner.is_some_and(|owner| usize::try_from(owner).is_ok_and(|n| members.contains(&n)))
        };
        // Занятость всеведущая; клетки самих членов группы свободны.
        let mut occupancy = self.occupancy_by_hex();
        for slot in occupancy.iter_mut() {
            if is_member(*slot) {
                *slot = None;
            }
        }
        let from_target = PassField::compute(sealed, target, occupant_lookup(&occupancy));
        let ranked = group_cells::ranked_cells(&from_target, |hex| {
            occupancy.get(hex).copied().flatten().is_some()
        });
        // Достижимость — волной каждого бойца от его клетки, сквозь своих.
        let fields: Vec<Option<PassField>> = members
            .iter()
            .map(|&body| {
                let placement = self.try_body(body)?;
                let mut own = self.walker_occupancy(body, placement);
                for slot in own.iter_mut() {
                    if is_member(*slot) {
                        *slot = None;
                    }
                }
                Some(self.walker_pass_field(body, sealed, placement.hex, &own))
            })
            .collect();
        let cells = group_cells::assign_group_cells(&ranked, members.len(), |member, hex| {
            fields[member]
                .as_ref()
                .is_some_and(|field| field.distance(hex).is_some())
        });
        let mut walkers = Vec::new();
        for (&body, cell) in members.iter().zip(cells) {
            let Some(cell) = cell else {
                eprintln!(
                    "kdr level {}: group order: body #{body} gets no free cell near hex {target}",
                    self.level.name
                );
                continue;
            };
            if self.order_player_move_ignoring(body, cell, &members) {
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
            "kdr level {}: group order to hex {target}: walking {started:?} (YOLO squad_group)",
            self.level.name
        );
        self.movement.group_walkers.clone_from(&started);
        self.movement.group_halt = false;
        self.tag_group_undo(&started);
        !started.is_empty()
    }

    /// Кадр ходьбы: групповой приказ закрыт, когда никто из его ходоков уже не идёт.
    pub(in crate::level::scene) fn close_finished_group_walk(&mut self) {
        if !self.movement.group_walkers.is_empty() && !self.group_walk_in_flight() {
            self.movement.group_walkers.clear();
            self.movement.group_halt = false;
        }
    }

    /// Занята ли клетка `hex` для остановки ходока группы `walker` другим из группы: стоящий (его клетка), идущий (клетка, куда он вошёл, и его конечная клетка). Конечные клетки разные, а встающие обходят чужие конечные — поэтому идущий дальше в худшем случае встанет на свою. {ВЫВ решение порта}.
    #[must_use]
    pub(in crate::level::scene) fn group_cell_taken(&self, walker: usize, hex: usize) -> bool {
        let mut mates: Vec<usize> = self.world.group.clone();
        mates.extend(self.movement.group_walkers.iter().copied());
        mates
            .into_iter()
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

    /// Слот `slot` — ходок группового приказа, а группа уже встала (один из группы заметил врага, [`Self::interrupt_walk_at_hex`]): снять ходьбу на клетке, куда он вошёл, тем же финишем, что у обрыва, без сообщения — `enemy_spotted` пишет только заметивший. `true` — слот снят. {ВЫВ решение порта}: у оригинала группового приказа игрока нет.
    pub(in crate::level::scene) fn halt_pending_group_mate(&mut self, slot: usize) -> bool {
        if !self.movement.group_halt {
            return false;
        }
        let Some(active) = self.movement.active.get(slot) else {
            return false;
        };
        if !self.movement.group_walkers.contains(&active.index) {
            return false;
        }
        let walker = active.index;
        let hex = active
            .body
            .reached_hex()
            .unwrap_or_else(|| self.body(walker).hex);
        // На клетке другого из группы не встаёт: идёт дальше, вопрос повторится на следующем проходе слота.
        if self.group_cell_taken(walker, hex) {
            return false;
        }
        let active = self.movement.active.remove(slot);
        if active.run_accuracy {
            self.apply_run_accuracy_fall(walker, active.body.hexes_traveled());
        }
        eprintln!(
            "kdr level {}: body #{walker}: group mate spotted an enemy -- halting at hex {hex} \
             (YOLO squad_group)",
            self.level.name
        );
        self.note_trace("group_halt", Some(walker), None, format!("hex={hex}"));
        self.halt_walk_at_hex(walker, hex, active.body.position(), active.body.facing());
        true
    }

    /// Менеджер курсора при группе: над интерфейсом — как был; над своим бойцом — выбор (щелчок выделит только его); над клеткой — ход; иначе (враг, дверь, предмет) — ничего: групповой стрельбы и действий нет. Без группы — `chosen` как есть.
    #[must_use]
    pub(in crate::level::scene) fn group_cursor_manager(
        &self,
        chosen: CursorManager,
    ) -> CursorManager {
        if self.world.group.is_empty() || chosen == CursorManager::Menu {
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
            _ if self.cursor_target_hex().is_some() => CursorManager::Move,
            _ => CursorManager::Null,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::core::config::{registered_default, Setting, YOLO_SQUAD_GROUP_KEY};

    /// Ключ зарегистрирован выключенным.
    #[test]
    fn the_key_is_registered_off() {
        assert_eq!(
            registered_default(YOLO_SQUAD_GROUP_KEY),
            Some(Setting::Int(0))
        );
    }
}
