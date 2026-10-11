//! Команды отладочного порта ([`crate::core::debug_port`]) на сцене уровня: только чтение, плюс пауза/шаг логики и снимок F11.

use crate::core::debug_port::{self, Command};
use crate::level::scene::*;
use std::fmt::Write as _;

impl GameScene {
    /// Ответить на запросы порта, пришедшие с прошлого кадра. Зовётся в начале тика сцены, до логики кадра: состояние целое.
    pub(in crate::level::scene) fn serve_debug_port(&mut self) {
        debug_port::serve(|line| self.debug_port_command(line));
    }

    /// Одна команда порта → текст ответа.
    pub(in crate::level::scene) fn debug_port_command(&mut self, line: &str) -> String {
        let command = match debug_port::parse(line) {
            Ok(command) => command,
            Err(error) => return error,
        };
        match command {
            Command::Help => debug_port::HELP.to_owned(),
            Command::State => self.stall_snapshot(),
            Command::Ring => self.debug_port_ring(),
            Command::Ai => self.turn.ring.debug_ai_report(),
            Command::Body(index) => self.debug_port_body(index),
            Command::Inv(index) => self.debug_port_inv(index),
            Command::Bodies => self.debug_port_bodies(),
            Command::Squad => self.debug_port_squad(),
            Command::Walks => self.debug_port_walks(),
            Command::Icons => self.debug_port_icons(),
            Command::Cursor => self.debug_port_cursor(),
            Command::Campaign => crate::logic::pol::runtime::peek(|campaign| {
                format!(
                    "queue: {}\nscript_holds_the_game={}",
                    campaign.queue().describe(),
                    campaign.script_holds_the_game()
                )
            })
            .unwrap_or_else(|| "кампания не установлена".to_owned()),
            Command::Pause => {
                debug_port::set_paused(true);
                "логика уровня на паузе (кадр рисуется); resume / step [n]".to_owned()
            }
            Command::Resume => {
                debug_port::set_paused(false);
                "логика уровня идёт".to_owned()
            }
            Command::Step(n) => {
                debug_port::step(n);
                format!("пропускаю {n} кадр(ов) логики, затем пауза")
            }
            Command::Dump => {
                self.request_scene_dump(false);
                "снимок сцены запрошен (как F11): блок `kdr DUMP` в лог, PNG в kdrport_logs/"
                    .to_owned()
            }
        }
    }

    fn debug_port_ring(&self) -> String {
        let mut out = format!(
            "level {} turn #{} side {:?} (code {:?}) progress {:?} combat_mode={} paused={}\n",
            self.level.name,
            self.turn.counter,
            self.turn.current_side(),
            self.turn.ring.current_side_code(),
            self.turn.ring.current_progress(),
            self.world.combat.current,
            debug_port::is_paused(),
        );
        out.push_str(&self.turn.ring.debug_slots());
        out
    }

    fn debug_port_body(&self, index: usize) -> String {
        let Some(placement) = self.try_body(index) else {
            return format!("тела #{index} нет");
        };
        let mut out = String::new();
        let _ = writeln!(
            out,
            "#{index} {:?} ({:?}) team={:?} section={:?} gone={}",
            placement.sys_name,
            placement.display_name,
            placement.team,
            placement.section,
            placement.is_gone()
        );
        let _ = writeln!(
            out,
            "hex {} pos ({:.2},{:.2},{:.2}) facing {:.1} spawn_hex {}",
            placement.hex,
            placement.position[0],
            placement.position[1],
            placement.position[2],
            placement.facing_degrees,
            placement.spawn_hex
        );
        let _ = writeln!(
            out,
            "mp {:?} stance {:?} gait {:?} activity_playing={}",
            placement.current_mp,
            placement.stance,
            placement.gait,
            self.activity_of_body(index)
        );
        let seen: Vec<usize> = self
            .visible_targets(index, |other| self.hostile_between(index, other))
            .map(Iterator::collect)
            .unwrap_or_default();
        let _ = writeln!(out, "sees hostile {seen:?}");
        out
    }

    /// `inv N`: склад тела по группам слотов (`crate::logic::death::GROUPS`), курсор быстрого доступа, здоровье, опыт, прокачка и запись героя, если есть.
    fn debug_port_inv(&self, index: usize) -> String {
        let Some(placement) = self.try_body(index) else {
            return format!("тела #{index} нет");
        };
        let mut out = String::new();
        let _ = writeln!(
            out,
            "#{index} {:?} ({:?}) role={:?}",
            placement.sys_name, placement.display_name, placement.role
        );
        for (group, column) in crate::logic::death::GROUPS {
            let items: Vec<String> = placement
                .inventory
                .iter_group(group)
                .map(|(slot, item)| format!("[{slot}] {item:?}"))
                .collect();
            let _ = writeln!(
                out,
                "{column:<11} {}",
                if items.is_empty() {
                    "-".to_owned()
                } else {
                    items.join(", ")
                }
            );
        }
        let _ = writeln!(
            out,
            "fast_access={} slot={:?}",
            placement.fast_access, placement.fast_access_slot
        );
        let _ = writeln!(
            out,
            "health {:?} experience {:?} levelup {:?}",
            placement.health, placement.experience, placement.levelup
        );
        let record = crate::logic::hero_records::lookup(&placement.sys_name);
        let _ = writeln!(
            out,
            "hero record: {}",
            record.map_or("нет".to_owned(), |record| format!(
                "{} item(s), {} implant(s), level {:?}",
                record.items.len(),
                record.implants.len(),
                record.experience.map(|experience| experience.level)
            ))
        );
        out
    }

    fn debug_port_bodies(&self) -> String {
        let mut out = String::from(
            "#    name                 team      hex   mp     gone  figure kind activity\n",
        );
        for (index, placement) in self.bodies() {
            let drawn = self.drawn_body(index);
            let kind = drawn
                .and_then(|instance| self.world.prepared.characters.get(instance))
                .map(|character| character.kind);
            let _ = writeln!(
                out,
                "{index:<4} {:<20} {:<9} {:<5} {:<6} {:<5} {:<6} {:<4} {}",
                placement.sys_name,
                placement.team,
                placement.hex,
                placement
                    .current_mp
                    .map_or_else(|| "-".to_owned(), |mp| mp.to_string()),
                placement.is_gone(),
                drawn.map_or_else(|| "-".to_owned(), |instance| instance.to_string()),
                kind.map_or_else(|| "-".to_owned(), |kind| kind.to_string()),
                self.activity_of_body(index)
            );
        }
        let owned = self
            .body_numbers()
            .filter(|number| self.drawn_body(*number).is_some())
            .count()
            + self
                .objects
                .corpses
                .iter()
                .filter(|corpse| corpse.display().drawn.is_some())
                .count();
        let _ = writeln!(
            out,
            "фигур в списке рисуемых: {}, из них у тел и трупов: {owned}",
            self.world.prepared.characters.len()
        );
        out
    }

    /// Отряд: список [`World::squad`] (с номером тела) и порядок панели HUD ([`Self::squad_panel_order`] — люди стороны 4).
    fn debug_port_squad(&self) -> String {
        let mut out = String::from("список отряда:\n");
        for member in &self.world.squad.members {
            let figure = member.body.and_then(|number| self.drawn_body(number));
            let _ = writeln!(
                out,
                "  {:<14} тело {:<6} фигура {}",
                member.person,
                member
                    .body
                    .map_or_else(|| "-".to_owned(), |n| format!("#{n}")),
                figure.map_or_else(|| "нет".to_owned(), |instance| instance.to_string()),
            );
        }
        let _ = writeln!(out, "панель HUD (люди стороны 4):");
        for number in self.squad_panel_order() {
            let _ = writeln!(
                out,
                "  #{number:<4} {:<14} фигура {}",
                self.body(number).sys_name,
                self.drawn_body(number)
                    .map_or_else(|| "нет".to_owned(), |instance| instance.to_string()),
            );
        }
        out
    }

    /// Что под курсором мыши прямо сейчас и почему курсор такой: снимок цепочки `select_manager` (цель, выделение, модификаторы) и ближних предметов на земле.
    fn debug_port_cursor(&mut self) -> String {
        let (width, height) = self.ui_canvas_i32();
        let (manager, kind) = self.debug_cursor_over_pick(width.max(1), height.max(1));
        let target = self.cursor_target();
        let mut out = format!(
            "под курсором: {}\nцель цепочки: {target:?}\nменеджер: {manager:?}  вид: {kind:?}  рисуется: {:?}  отказ атаки по предмету: {:?}\nвыделение: {:?}  модификаторы: {:?}\nнад HUD: {}  ввод заперт: {}\n",
            self.debug_cursor_pick_note(width.max(1), height.max(1)),
            self.cursor_kind(),
            self.attack_item_refusal(),
            self.cursor_selection(),
            cursor_manager::adviser(self.input.held_keys, self.sticky_modes()),
            self.cursor_over_ui(width.max(1), height.max(1)),
            self.player_input_locked(),
        );
        match self.cursor.pick {
            Some(Pick::Body { id, point, .. }) => {
                let index = id as usize;
                match self.try_body(index) {
                    Some(body) => out.push_str(&format!(
                        "тело #{index} {:?} команда={:?} живо (запись есть)\n",
                        body.sys_name, body.team
                    )),
                    None => out.push_str(&format!(
                        "тело #{index}: записи нет = ТРУП (луч попал в модель мёртвого); трупов с этим номером: {}\n",
                        self.objects.corpses.of_number(index).count()
                    )),
                }
                out.push_str(&format!("точка попадания: {point:?}\n"));
            }
            Some(Pick::Hex { hex, point, .. }) => {
                out.push_str(&format!(
                    "гекс {hex}; объект use на гексе: {:?}; точка {point:?}\n",
                    self.usable_object_on_hex(hex)
                ));
                if let Some(grid) = self
                    .world
                    .grid
                    .as_ref()
                    .and_then(|grid| grid.hexes.get(hex))
                {
                    let center = grid.center;
                    let near: Vec<_> = self
                        .objects
                        .drops
                        .iter()
                        .filter(|(_, ground)| {
                            let at = ground.position;
                            (at[0] - center[0]).hypot(at[1] - center[1]) < 2.0
                        })
                        .map(|(number, _)| number)
                        .collect();
                    out.push_str(&format!(
                        "предметов на земле в радиусе 2.0 от гекса: {} {near:?}\n",
                        near.len()
                    ));
                }
            }
            Some(Pick::Named { id, .. }) => out.push_str(&format!(
                "объект #{id}: {:?}\n",
                self.object_name_by_index(id as usize)
            )),
            _ => out.push_str("под курсором ничего\n"),
        }
        out
    }

    /// Значки врагов в порядке кадра HUD (номер на значке = позиция + 1), ячейка `PlayerTeamSpectator` и живая видимость отрядом.
    fn debug_port_icons(&self) -> String {
        let (width, height) = self.ui_canvas_i32();
        let frame = self.icon_frame(width.max(1), height.max(1));
        let mut out = format!(
            "ход игрока (флаг +0x14)={} список={:?}\n",
            self.squad_turn_flag(),
            self.sighting.enemy_icon_roster
        );
        for icon in &frame.enemies {
            let body = icon.body;
            out.push_str(&format!(
                "{:>2}  #{body} {:?} ячейка={} нарисован={} виден_отрядом={} рамка={}\n",
                icon.number,
                self.body(body).sys_name,
                self.squad_icon_cell(body),
                self.sighting.drawn_marks.contains(&body),
                self.squad_sees_body(body),
                icon.selected,
            ));
        }
        if frame.enemies.is_empty() {
            out.push_str("значков нет\n");
        }
        out
    }

    fn debug_port_walks(&self) -> String {
        let mut out = String::new();
        for active in &self.movement.active {
            let _ = writeln!(
                out,
                "walk #{}: {} of {} hexes, camera_follows={}, interruptible={}",
                active.index,
                active.body.hexes_traveled(),
                active.body.path().len(),
                active.camera_follows,
                active.interruptible
            );
        }
        if let Some(rotation) = &self.turn.active_rotation {
            let _ = writeln!(out, "rotation #{}", rotation.index);
        }
        if let Some(shot) = &self.inflight.shot {
            let _ = writeln!(out, "shot by #{}", shot.activity.shooter);
        }
        for throw in &self.inflight.throws {
            let _ = writeln!(out, "grenade by #{}", throw.thrower);
        }
        if let Some(reaction) = &self.movement.reaction {
            let _ = writeln!(
                out,
                "reaction queue: walker #{}, shooters {:?}",
                reaction.walker, reaction.queue
            );
        }
        let _ = writeln!(
            out,
            "activity_in_flight={} owner={:?} camera takes={} damage takes={}",
            self.activity_in_flight(),
            self.activity_owner(),
            self.rig.takes.len(),
            self.rig.damage_takes.len()
        );
        out
    }
}
