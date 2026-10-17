//! Тактика: YOLO «группа отряда» (`port.yolo.squad_group`): выделение нескольких бойцов, групповой приказ идти, групповые стойки.
//!
//! {ВЫВ решение порта} У оригинала игрок выделяет одно тело (`GameForm+0x30`); групповая ходьба `PoL::MultiMoveActivity` (`sub_5ADBC0`) есть только у скриптов. Функция живёт за галкой и общим YOLO; выключено — ни одна клавиша сюда не ведёт.

use crate::level::scene::*;

impl GameScene {
    /// Включена ли функция (общий YOLO и своя галка).
    #[must_use]
    #[expect(dead_code, reason = "подключается в задаче 4")]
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
    #[expect(dead_code, reason = "подключается в задаче 4")]
    pub(in crate::level::scene) fn select_whole_squad(&mut self) {
        if !self.squad_group_on() || self.selection_input_locked() {
            return;
        }
        let all = self.group_candidates();
        self.set_squad_group(&all);
    }

    /// Shift+цифра: боец слота `slot` (с 1) входит в группу (или выходит, если уже в ней); при одиночном выборе группа = {выбранный, боец}; ни группы, ни выбора — обычный выбор слота.
    #[expect(dead_code, reason = "подключается в задаче 4")]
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
