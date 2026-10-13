//! Тактика: YOLO «подвинуть союзника» (E5), как в Fallout 2.
//!
//! {ВЫВ решение порта} У оригинала такой возможности нет: его режим `Swap` (`SwapCursorMgr`, клик `sub_569320`, клавиша `G`) в порте не подключён ([`CursorManager::Swap`]) и не двигает тело в сторону. Функция живёт за галкой `port.yolo.push_ally` ([`crate::core::config::YOLO_PUSH_ALLY_KEY`]) и общим YOLO; выключено -- клавиша `D` ничего не включает, курсор и клик прежние.
//!
//! # Как пользоваться
//!
//! Зажать «Подвинуть» (действие реестра `push_aside`, по умолчанию `D`) -- курсор над союзником меняется на картинку `CT_SWAP` (готовый ресурс `Cursors.txt`, нового рисунка нет) с подписью «Подвинуть: Имя» и ценой в очках действия; щелчок двигает. Пока клавиша зажата, щелчок по карте ходьбы не начинает.
//!
//! # Кого можно подвинуть
//!
//! Живого человека (не технику, не сидящего в машине), не себя, не врага: проверка отношения [`GameScene::hostile_between`] в обе стороны, как у остальной тактики. Свои бойцы и мирные подходят. Подвинуть можно только СОСЕДА выбранного бойца (вплотную): издалека -- отказ «подойдите вплотную».
//!
//! # КУДА двигать (правило порта, чтобы владелец мог его оспорить)
//!
//! Кандидаты -- шесть соседних гексов того, кого двигают, достижимых ОДНИМ шагом по тому же полю проходимости, что и обычная ходьба ([`PassField`], занятость ходока), кроме:
//! 1. гекса самого толкающего (он занят);
//! 2. гекса с огнём ([`AudioState::effects`]);
//! 3. гекса на ПУТИ толкающего, если у того есть недоведённый заказ ([`crate::logic::walkers`]): путь строится от места толкающего до его цели;
//! 4. гекса, который занят врагом или стоит вплотную к нему (враг цели ИЛИ толкающего).
//!
//! Из оставшихся берётся лучший по тройке (ранг направления, цена ребра, номер гекса). Ранг считается от направления «толкающий -> цель» (`d0`), потому что толкающий собирается пройти дальше ЧЕРЕЗ место цели: гекс «по ходу» (0) перегородил бы проход, соседние по ходу (±1) оставляют узкое место, а гексы сбоку от толкающего (±2, они соседи обоих) уводят цель с линии. Порядок: ±2 (ранг 0) -> ±1 (ранг 1) -> прямо вперёд (ранг 2). Дальше дешевле ребро (меньше очков), затем меньший номер гекса -- чтобы выбор был повторяемым. Нет ни одного -- отказ «некуда».
//!
//! # Цена
//!
//! Только в бою ([`World::combat`], вне боя очки не тратятся, как при ходьбе): толкающий платит ОД одного шага по СВОЕМУ текущему режиму (`mp_per_hex` уже учитывает шаг/бег и стойку, [`GameScene::set_gait`]); тот, кого двигают, платит свой шаг по СВОЕМУ режиму -- его ходьба в один гекс идёт обычным списанием ([`activity::DRV_UPDATE_MP`]). Не хватает очков у любого из двоих -- отказ с репликой, ничего не списано. Толкающий сам не сходит с места.
use crate::level::scene::*;
use crate::logic::path::PassField;

/// Слово флагов ходьбы сдвигаемого: списание очков, отказ без очков, урон опасной зоны -- без дрожащих драйверов прерывания и сообщения игрока ({ВЫВ} одна клетка по воле союзника не повод для «обнаружен враг»; биты те же, что у слова ИИ [`activity::MASK_MOVE`] за вычетом `0x2`, `0x80`, `0x100`, `0x200`).
const MASK_MOVE_PUSHED: u32 =
    activity::DRV_UPDATE_MP | activity::DRV_MP_LIMIT | activity::DRV_ZONE_DAMAGE;

/// Принятый план сдвига.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::level::scene) struct PushPlan {
    /// Кого двигают.
    pub(in crate::level::scene) target: usize,
    /// Куда он шагнёт.
    pub(in crate::level::scene) to_hex: usize,
    /// Цена толкающему (`0` вне боя).
    pub(in crate::level::scene) pusher_cost: i32,
    /// Цена тому, кого двигают (`0` вне боя).
    pub(in crate::level::scene) target_cost: i32,
}

/// Почему сдвиг невозможен.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::level::scene) enum PushRefusal {
    /// Враг, техника, сидящий в машине, мёртвый, он сам.
    NotAlly,
    /// Не сосед выбранного.
    Far,
    /// Нет свободного соседнего гекса по правилу.
    NoRoom,
    /// Не хватает очков у толкающего.
    PusherPoints,
    /// Не хватает очков у того, кого двигают.
    TargetPoints,
    /// У одного из двоих нет снимка движения (машина, торговец) или нет сетки.
    CannotMove,
}

impl PushRefusal {
    /// Реплика отказа (лента сообщений и красная строка подсказки курсора).
    pub(in crate::level::scene) fn line(self, target_name: &str) -> String {
        match self {
            PushRefusal::NotAlly => "Подвинуть можно только союзника или мирного.".to_owned(),
            PushRefusal::Far => "Слишком далеко: подойдите вплотную.".to_owned(),
            PushRefusal::NoRoom => "Некуда подвинуть.".to_owned(),
            PushRefusal::PusherPoints => "Не хватает очков действия.".to_owned(),
            PushRefusal::TargetPoints => format!("У {target_name} не хватает очков действия."),
            PushRefusal::CannotMove => "Этого не сдвинуть.".to_owned(),
        }
    }
}

impl GameScene {
    /// Включён ли режим «подвинуть» прямо сейчас: галка, зажатая клавиша, выбранный боец, курсор над картой, форма игрока свободна.
    #[must_use]
    pub(in crate::level::scene) fn push_mode_on(&self) -> bool {
        self.input.push_held
            && self.world.selected.is_some()
            && !self.game_form_under_modal()
            && !self.player_input_locked()
            && self.cursor.manager != CursorManager::Menu
            && yolo_on(crate::core::config::YOLO_PUSH_ALLY_KEY)
    }

    /// Имя тела для реплик: отображаемое, иначе системное.
    fn push_label(&self, index: usize) -> String {
        self.try_body(index)
            .map(|placement| {
                if placement.display_name.trim().is_empty() {
                    placement.sys_name.clone()
                } else {
                    placement.display_name.clone()
                }
            })
            .unwrap_or_else(|| "?".to_owned())
    }

    /// Стоит ли в гексе `hex` или вплотную к нему кто-то враждебный цели или толкающему.
    fn enemy_at_or_beside(
        &self,
        sealed: &SealedGrid,
        pusher: usize,
        target: usize,
        hex: usize,
    ) -> bool {
        let (x, y) = (hex / sealed.height, hex % sealed.height);
        let near: Vec<usize> = (0..crate::logic::grid::EDGES)
            .filter_map(|dir| sealed.neighbour(x, y, dir))
            .chain(std::iter::once(hex))
            .collect();
        self.bodies().any(|(number, placement)| {
            number != target
                && number != pusher
                && near.contains(&placement.hex)
                && !self.is_gone(number)
                && (self.hostile_between(target, number) || self.hostile_between(pusher, number))
        })
    }

    /// План сдвига `target` бойцом `pusher` по правилам модуля.
    pub(in crate::level::scene) fn plan_push(
        &self,
        pusher: usize,
        target: usize,
    ) -> Result<PushPlan, PushRefusal> {
        let sealed = self
            .world
            .sealed_grid
            .as_ref()
            .ok_or(PushRefusal::CannotMove)?;
        let p = self.try_body(pusher).ok_or(PushRefusal::CannotMove)?;
        let t = self.try_body(target).ok_or(PushRefusal::NotAlly)?;
        if pusher == target
            || self.is_gone(target)
            || t.is_vehicle
            || self.carrier_of(target).is_some()
            || self.hostile_between(pusher, target)
            || self.hostile_between(target, pusher)
        {
            return Err(PushRefusal::NotAlly);
        }
        if p.is_vehicle {
            return Err(PushRefusal::CannotMove);
        }
        let pusher_move = p.movement.as_ref().ok_or(PushRefusal::CannotMove)?;
        let target_move = t.movement.as_ref().ok_or(PushRefusal::CannotMove)?;
        // Сосед: направление «толкающий -> цель».
        let (px, py) = (p.hex / sealed.height, p.hex % sealed.height);
        let ahead = (0..crate::logic::grid::EDGES)
            .find(|&dir| sealed.neighbour(px, py, dir) == Some(t.hex))
            .ok_or(PushRefusal::Far)?;
        // Очки (только в бою).
        let (pusher_cost, target_cost) = if self.world.combat.current {
            (pusher_move.mp_per_hex, target_move.mp_per_hex)
        } else {
            (0, 0)
        };
        if self.world.combat.current {
            if pusher_move.overloaded || p.current_mp.unwrap_or(0) < pusher_cost {
                return Err(PushRefusal::PusherPoints);
            }
            if t.current_mp.is_some_and(|mp| mp < target_cost) {
                return Err(PushRefusal::TargetPoints);
            }
        }
        // Путь толкающего к недоведённой цели -- на нём цель не оставляем.
        let route: std::collections::HashSet<usize> = self
            .turn
            .walkers
            .target_of(pusher)
            .and_then(|goal| {
                let occupancy = self.walker_occupancy(pusher, p);
                PassField::compute(sealed, p.hex, occupant_lookup(&occupancy)).path_to(sealed, goal)
            })
            .map(|path| path.into_iter().collect())
            .unwrap_or_default();
        let occupancy = self.walker_occupancy(target, t);
        let field = PassField::compute(sealed, t.hex, occupant_lookup(&occupancy));
        let (tx, ty) = (t.hex / sealed.height, t.hex % sealed.height);
        let mut best: Option<((u8, i32, usize), usize)> = None;
        for dir in 0..crate::logic::grid::EDGES {
            let Some(to) = sealed.neighbour(tx, ty, dir) else {
                continue;
            };
            if to == p.hex
                || field.distance(to) != Some(1)
                || self.audio.effects.fire_amount_at(to).is_some()
                || route.contains(&to)
                || self.enemy_at_or_beside(sealed, pusher, target, to)
            {
                continue;
            }
            let rank = match (dir + crate::logic::grid::EDGES - ahead) % crate::logic::grid::EDGES {
                2 | 4 => 0,
                1 | 5 => 1,
                _ => 2,
            };
            let key = (rank, sealed.hexes[t.hex].costs[dir], to);
            if best.is_none_or(|(known, _)| key < known) {
                best = Some((key, to));
            }
        }
        let (_, to_hex) = best.ok_or(PushRefusal::NoRoom)?;
        Ok(PushPlan {
            target,
            to_hex,
            pusher_cost,
            target_cost,
        })
    }

    /// Вид курсора, пока включён режим «подвинуть»: `None` -- режим не включён, решает обычная цепочка.
    #[must_use]
    pub(in crate::level::scene) fn push_cursor_kind(&self) -> Option<CursorKind> {
        if !self.push_mode_on() {
            return None;
        }
        let selected = self.world.selected?;
        Some(match self.cursor.pick {
            Some(Pick::Body { id, .. }) => match self.plan_push(selected, id as usize) {
                Ok(_) => CursorKind::Swap,
                Err(_) => CursorKind::CannotMove,
            },
            // Пока клавиша зажата, щелчок по земле ничего не делает -- стрелка, не «можно идти».
            _ => CursorKind::Normal,
        })
    }

    /// Строки подсказки курсора в режиме «подвинуть»: имя цели с подписью и цена либо красная причина отказа. `None` -- режим не включён.
    pub(in crate::level::scene) fn push_cursor_lines(
        &self,
    ) -> Option<[Option<(String, u32)>; crate::logic::cursors::HINT_LINES]> {
        use crate::logic::cursors::{HINT_REFUSAL, HINT_TEXT};
        if !self.push_mode_on() {
            return None;
        }
        let selected = self.world.selected?;
        let mut lines: [Option<(String, u32)>; crate::logic::cursors::HINT_LINES] =
            Default::default();
        let Some(Pick::Body { id, .. }) = self.cursor.pick else {
            return Some(lines);
        };
        let target = id as usize;
        let name = self.push_label(target);
        match self.plan_push(selected, target) {
            Ok(plan) => {
                lines[0] = Some((format!("Подвинуть: {name}"), HINT_TEXT));
                if self.world.combat.current {
                    lines[1] = Some((
                        format!("{} + {}", plan.pusher_cost, plan.target_cost),
                        HINT_TEXT,
                    ));
                }
            }
            Err(refusal) => {
                lines[0] = Some((name.clone(), HINT_TEXT));
                lines[1] = Some((refusal.line(&name), HINT_REFUSAL));
            }
        }
        Some(lines)
    }

    /// Щелчок в режиме «подвинуть»: сдвиг цели под курсором. `true` -- сдвиг пошёл.
    pub(in crate::level::scene) fn push_ally_at_cursor(&mut self) -> bool {
        let Some(pusher) = self.world.selected else {
            return false;
        };
        let Some(Pick::Body { id, .. }) = self.cursor.pick else {
            return false;
        };
        let target = id as usize;
        // Живой пересчёт движения обоих, как врата ходьбы.
        self.refresh_movement_of(pusher);
        self.refresh_movement_of(target);
        let name = self.push_label(target);
        let plan = match self.plan_push(pusher, target) {
            Ok(plan) => plan,
            Err(refusal) => {
                self.post_message(refusal.line(&name));
                return false;
            }
        };
        // Сначала шаг цели (его же гейты могут отказать), потом плата толкающего -- отказ ничего не списывает.
        if !self.start_move_along(target, &[plan.to_hex], MASK_MOVE_PUSHED) {
            self.post_message(PushRefusal::CannotMove.line(&name));
            return false;
        }
        if plan.pusher_cost > 0 {
            if let Some(placement) = self.try_body_mut(pusher) {
                placement.current_mp = placement.current_mp.map(|mp| mp - plan.pusher_cost);
            }
        }
        let pusher_name = self.push_label(pusher);
        // Необратимое для «отмены хода»: запечатывает трассой.
        self.note_trace(
            "push_ally",
            Some(pusher),
            Some(target),
            format!(
                "to_hex={} cost={}+{}",
                plan.to_hex, plan.pusher_cost, plan.target_cost
            ),
        );
        self.post_message(format!("{pusher_name} подвинул: {name}."));
        self.cursor.pick_dirty = true;
        true
    }
}
