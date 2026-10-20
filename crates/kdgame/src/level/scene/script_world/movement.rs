//! Ходьба тел по скрипту: клетка цели, подход к клетке, движение тела.

use super::*;

impl GameScene {
    /// Клетка тела `name`, а без живого тела — клетка места его смерти
    /// ([`crate::logic::pol::death_place`]).
    pub(super) fn script_target_cell(&self, name: &str) -> Option<(i32, i32)> {
        if let Some(body) = self.body_by_sys_name(name).filter(|&b| !self.is_gone(b)) {
            return self.route_xy_of_hex(self.body(body).hex);
        }
        let point = crate::logic::pol::death_place::of(name)?;
        Some(crate::logic::hex::world_to_hex_coords(point[0], point[1]))
    }

    /// Клетка подхода к ЖИВОМУ телу `name` для `kdr_runto` (`{ВЫВ ПОРТА}`): ближайший по волне от
    /// `mover` свободный сосед его гекса. Клетка самого тела занята, путь к ней пуст, и акт
    /// заканчивался ничем — у `game.exe` подход к телу `sub_5AF450` (E1 scene6: chill к troy)
    /// встаёт рядом. Нет живого тела или достижимого соседа — `None` (тогда клетка тела/места
    /// смерти, [`Self::script_target_cell`]).
    pub(super) fn script_approach_cell(&self, mover: usize, name: &str) -> Option<(i32, i32)> {
        let target = self.body_by_sys_name(name).filter(|&b| !self.is_gone(b))?;
        if target == mover {
            return None;
        }
        let grid = self.world.grid.as_ref()?;
        let (tx, ty) = grid.coords(self.body(target).hex)?;
        let sealed = self.world.sealed_grid.as_ref()?;
        let occupancy = self.walker_occupancy(mover, self.body(mover));
        let field = self.walker_pass_field(mover, sealed, self.body(mover).hex, &occupancy);
        let start = self.body(mover).hex;
        (0..6)
            .filter_map(|dir| grid.neighbour(tx, ty, dir))
            .filter_map(|hex| {
                if hex == start {
                    return Some((0, hex));
                }
                let steps = field.path_to(sealed, hex).filter(|path| !path.is_empty())?;
                Some((steps.len(), hex))
            })
            .min()
            .and_then(|(_, hex)| self.route_xy_of_hex(hex))
    }

    /// Шаги 3–7 `PoL::MovePersonAct::start` для уже найденного тела.
    pub(super) fn script_move_body(
        &mut self,
        body: usize,
        sys_id: &str,
        x: i32,
        y: i32,
        gait: crate::logic::pol::world::MoveGait,
    ) -> Option<crate::logic::pol::world::ScriptMove> {
        let grid = self.world.grid.as_ref()?;
        // Шаг 3. Границы — по `dword_70FC4C+4`/`+8`.
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            eprintln!(
                "kdrport level {}: script move: ({x},{y}) is off the map",
                self.level.name
            );
            return None;
        };
        let Some(target_hex) = grid.index(x, y) else {
            eprintln!(
                "kdrport level {}: script move: ({x},{y}) is off a {}x{} map",
                self.level.name, grid.width, grid.height
            );
            return None;
        };
        // Шаг 4. Уже там.
        let start_hex = self.body(body).hex;
        if start_hex == target_hex {
            eprintln!(
                "kdrport level {}: script move: {sys_id} already stands on ({x},{y})",
                self.level.name
            );
            return None;
        }
        // Шаг 5. Маршрут. Перед `sub_55C2E0` идёт `sub_55C270(entity, 0, 0, 3)` — свежая волна, что и есть пересчёт поля здесь.
        // Занятость walker-ная: скриптовая езда техники (и пеший скрипт) строится той же волной, что приказ игрока (полоса корпуса — в волне, [`Self::walker_pass_field`], враги не занимают клетки ТЕХНИКЕ игрока), [`Self::walker_occupancy`].
        let sealed = self.world.sealed_grid.as_ref()?;
        let occupancy = self.walker_occupancy(body, self.body(body));
        let field = self.walker_pass_field(body, sealed, start_hex, &occupancy);
        let sealed = self.world.sealed_grid.as_ref()?;
        let path = field.path_to(sealed, target_hex).unwrap_or_default();
        if path.is_empty() {
            eprintln!(
                "kdrport level {}: script move: hex {target_hex} is unreachable from {start_hex} for \
                 {sys_id} -- the act finishes, silently, as the original's does",
                self.level.name
            );
            return None;
        }
        // Шаг 6. Строка походки и то, что она вытеснила.
        let saved = self.script_apply_gait(body, gait)?;
        // Шаг 7. Активность. При (диагностируемых) отказах `start_move_along` — нет снимка движения, нет замеряемой скорости клипа — параметры возвращаются сразу, чтобы не ходившее тело не осталось сидеть до конца уровня.
        if !self.start_move_along(body, &path, activity::MASK_MOVE_SCRIPT) {
            self.script_restore_gait(saved);
            return None;
        }
        Some(saved)
    }
}
