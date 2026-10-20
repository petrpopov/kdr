//! Тактика: доведение недошедших бойцов (`Walkers`), см. [`crate::logic::walkers`].

use crate::level::scene::*;

impl GameScene {
    /// Запас тела в гексах ПО ЖИВЫМ ДАННЫМ — слот 3 стратегии движения (`sub_581A90`, [`movepoints::hex_budget`]): вес и очки пересчитываются в момент вопроса, как у читателей оригинала. Тела нет или у него нет снимка движения (торговец) -- `0`.
    #[must_use]
    pub(in crate::level::scene) fn walk_budget_hexes(&mut self, index: usize) -> u32 {
        self.refresh_movement_of(index);
        let Some(placement) = self.try_body(index) else {
            return 0;
        };
        let Some(movement) = placement.movement.as_ref() else {
            return 0;
        };
        movepoints::hex_budget(
            placement.current_mp.unwrap_or(0),
            movement.mp_per_hex,
            movement.overloaded,
        )
    }

    /// Старт любой из шести активностей тела (движение, стрельба, бросок, поворот, посадка, высадка): `ActivityStatusSender` (`sub_5C1130`) шлёт телу код `43` с грузом `0`, и наблюдатель таблицы (`sub_571100`) стирает его ячейку; груз `1` (конец активности) её сохраняет. Заодно сбрасывается невыполненная пометка «заказ длиннее запаса» -- она принадлежала прежнему заказу.
    pub(in crate::level::scene) fn note_activity_started(&mut self, body: usize) {
        // YOLO «отмена хода»: любая другая активность (поворот, выстрел, бросок, посадка) запечатывает отмену; сам старт ходьбы идёт через [`Self::note_walk_started`].
        self.seal_move_undo();
        self.note_walk_started(body);
    }

    /// Часть [`Self::note_activity_started`], общая со стартом ходьбы: стирает запись недошедшего и пометку заказа.
    pub(in crate::level::scene) fn note_walk_started(&mut self, body: usize) {
        self.turn.walkers.erase(body);
        self.turn.walker_orders.remove(&body);
    }

    /// Хвост [`Self::order_player_move`]: заказ игрока длиннее запаса ждёт конца действия (`outruns`) либо нет. Вызывается ПОСЛЕ запуска ходьбы, потому что сам запуск стирает прежнее ([`Self::note_activity_started`]).
    pub(in crate::level::scene) fn note_player_walk_order(
        &mut self,
        body: usize,
        target_hex: usize,
        outruns: bool,
    ) {
        if outruns {
            self.turn.walker_orders.insert(body, target_hex);
        } else {
            self.turn.walker_orders.remove(&body);
        }
    }

    /// Конец действия менеджера хода -- слот 4 `sub_56DAC0` внутри `sub_570460`: заказ, чей путь был длиннее запаса, записывает тело в таблицу с целью заказа ([`crate::logic::walkers::WalkerTable::add`]). Зовётся из общего хвоста конца подхода ([`Self::finish_approaches`]): дошёл боец, остановился запасом или оборван замеченным врагом -- запись одна и та же.
    pub(in crate::level::scene) fn finish_walker_order(&mut self, actor: usize) {
        let Some(target) = self.turn.walker_orders.remove(&actor) else {
            return;
        };
        if self.is_gone(actor) {
            return;
        }
        let recorded = self.turn.walkers.add(actor, target);
        eprintln!(
            "kdrport level {}: body #{actor} did not reach hex {target} -- {}",
            self.level.name,
            if recorded {
                "remembered as a walker (sub_56CA00)"
            } else {
                "the walker table is full (8), not remembered"
            }
        );
    }

    /// `sub_568070` + запуск `sub_56AE20`: довести тело `body` до цели из таблицы. Ничего не делает (запись остаётся), если тело выбыло или его запас `0` ({ДИЗ `0x568070..0x5680BC`}: слот 5 и слот 7 тела, у каждого найденного `стратегия.слот3() == 0` -- отказ). Иначе ячейка освобождается, и ТОТ ЖЕ заказ, что делает клик, строится заново от места, где тело стоит ([`Self::order_player_move`]); если путь опять длиннее запаса, по концу действия тело запишется снова. `true` -- заказ принят (даже если ходьба не пошла: цель уже занята им самим или недостижима -- ячейка при этом уже пуста, зацикливания нет).
    pub(in crate::level::scene) fn bring_walker(&mut self, body: usize) -> bool {
        let Some(target) = self.turn.walkers.target_of(body) else {
            return false;
        };
        if self.is_gone(body) || self.walk_budget_hexes(body) == 0 {
            return false;
        }
        self.turn.walkers.erase(body);
        eprintln!(
            "kdrport level {}: bringing walker #{body} on to hex {target}",
            self.level.name
        );
        // YOLO «отмена хода»: стёртая запись возвращается отменой довода (читает `snapshot_for_undo`).
        self.turn.walker_before_bring = Some(target);
        self.order_player_move(body, target);
        self.turn.walker_before_bring = None;
        true
    }

    /// Клавиша `C` ({ДИЗ `sub_56A420`}: `byte_70DB88[46]`, при `alternate-sit-key` -- `T`/`20`): выбранный боец, если он в таблице, идёт дальше (`sub_568180` -> `sub_568070` -> `sub_56AE20`). Не в таблице или запас нуль -- ничего. Как всякая клавиша мира, достижима только когда форма игрока свободна ([`Self::player_input_locked`]).
    pub(in crate::level::scene) fn bring_selected_walker(&mut self) {
        if self.player_input_locked() {
            return;
        }
        let Some(selected) = self.world.selected else {
            return;
        };
        self.bring_walker(selected);
    }

    /// Состояние 4 `sub_569F30` начато: ход передан, но кольцу его пока не отдаём (замена прямого `end_turn_current` в конце хода игрока).
    pub(in crate::level::scene) fn begin_catch_up(&mut self) {
        self.turn.catching_up = true;
    }

    /// Кадр состояния 4 `sub_569F30` ({ДИЗ: `case 4`}): пока действие идёт, форма его ведёт и сюда не доходит; когда свободна -- первая по порядку ячеек запись, которую можно вести, пускается в путь и кадр кончается (следующий опять сюда); пригодных нет -- состояние 5, ход уходит кольцу. Записи с нулевым запасом остаются в таблице нетронутыми (так и у оригинала).
    pub(in crate::level::scene) fn pump_catch_up(&mut self) {
        if !self.turn.catching_up {
            return;
        }
        if !self.player_side_has_the_turn() {
            self.turn.catching_up = false;
            return;
        }
        if self.activity_in_flight() {
            return;
        }
        let order: Vec<usize> = self.turn.walkers.iter().map(|walker| walker.body).collect();
        for body in order {
            if self.bring_walker(body) {
                return;
            }
        }
        self.turn.catching_up = false;
        self.turn.ring.end_turn_current();
    }
}
