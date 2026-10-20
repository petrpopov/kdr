//! Драйвер хода в форме оригинала — СЕМИСЛОТОВОЕ кольцо сторон, тикающее КАЖДЫЙ КАДР, `sub_557150`.
//! [`crate::logic::turn::TurnManager`] моделирует передачу хода дискретным запросом («передай ход
//! сейчас»): когда его писали, ИИ тикать было нечему. У оригинала такого вызова нет: `sub_510280`
//! (слот 3 vtable `UsualLogicFrame`) зовёт `sub_557150` раз в кадр, а сторона заканчивает ход,
//! СООБЩАЯ об этом из собственного тика; эта форма нужна, потому что ход ИИ считается и
//! показывается в одном кадре.
//!
//! # `sub_557150` по декомпиляции
//!
//! Контейнер `{ current: u32; slots: [BasePlayer*; 7] }`; `current == 7` — часовой «ход не
//! начинался» ([`NO_TURN`]). Сторона тикается через слот 2 vtable (`+8`) с одним `int*`: `NULL` для
//! не текущей и указатель на обнулённую локальную для текущей; `*arg == 1` после возврата — «моя
//! сторона закончила ход».
//!
//! ```text
//! if slots[0] == NULL: return                        -- the whole driver is gated on SLOT 0
//! if current == 7:
//!     current = 0
//!     fire {slots[0].side_code, phase 0}             -- "began"
//!     return                                         -- nothing is ticked on this frame
//! for i in 0..7: if slots[i] && i != current: slots[i]->tick(NULL)
//! done = 0; slots[current]->tick(&done)
//! if done == 1:
//!     fire {slots[current].side_code, phase 1}       -- "ended"
//!     if sub_5C3800() != 0 && slots[current].side_code == 4:
//!         goto FIRE_BEGAN                            -- out of combat the PLAYER keeps the turn
//!     do { current = (current + 1) % 7 } while slots[current] == NULL
//!     switch slots[current].side_code:               -- 2/4/8 only; any other code sends nothing
//!         2 -> "game_new_enemy_turn"   4 -> "game_new_turn"   8 -> "game_new_neutral_turn"
//!     FIRE_BEGAN: fire {slots[current].side_code, phase 0}
//! ```
//!
//! Три детали, каждая воспроизведена намеренно:
//! * вход тестирует **именно слот 0**, а не «любой занятый»: кольцо с пустым слотом 0 не делает
//!   ничего;
//! * шаг кольца — `do`/`while`: сдвигается минимум на слот и затем пропускает пустые;
//! * на ветке «игрок вне боя» «закончил» всё равно срабатывает и сразу за ним новое «начал» для ТОЙ
//!   ЖЕ стороны, `current` не сдвинут, `game_new_*` нет. `sub_5C3800` — флаг боевого режима порта
//!   ([`crate::logic::turn`], «вне боя»): ненулевой ровно когда игра ВНЕ боя, поэтому параметр назван по
//!   тому, что ветка ДЕЛАЕТ.
//!
//! # Чего в модуле нет
//!
//! Он ничего не решает про ПОВЕДЕНИЕ ИИ: место компьютерной стороны держит
//! [`crate::logic::ai_turn::AiSide`] и раз в кадр отдаёт ему мир (как `sub_557040` с корнем дерева).
//! [`crate::logic::turn`] хранит [`crate::logic::turn::Side`] и [`crate::logic::turn::mp_restore`]; кольцо зовёт их
//! через слушатель сцены.

use crate::logic::ai_turn::{AiSide, AiWorld};

/// Размер контейнера оригинала — семь слотов сторон.
pub const SLOTS: usize = 7;

/// Часовой `current` контейнера: «ход ещё не начинался».
pub const NO_TURN: usize = 7;

/// Код стороны игрока (литерал `4` в `sub_557150`).
pub const PLAYER_SIDE_CODE: i32 = 4;

/// Одно место кольца: всё, что можно тикать раз в кадр и что сообщает о завершении хода.
pub trait SidePlayer: std::fmt::Debug {
    /// Код фракции, под которым играет сторона: `4` игрок, `2` враг, `8` гражданские.
    fn side_code(&self) -> i32;

    /// Один кадр стороны. `done` — `None` для не текущей, `Some(flag)` для текущей; запись `true`
    /// значит «моя сторона закончила».
    /// `world` — то, чем думает компьютерная сторона: у оригинала дерево поведения достаёт мир
    /// через глобальные синглтоны, порт передаёт его параметром. Человеческая сторона его
    /// игнорирует.
    fn tick(&mut self, world: &mut dyn AiWorld, done: Option<&mut bool>);

    /// Ход этой стороны только что начался.
    /// Шов порта для игрока с состоянием на ход ([`ComputerPlayer`] сбрасывает, кто отыграл);
    /// дерево оригинала так же хранит узлы между ходами.
    fn begin_turn(&mut self) {}

    /// Насколько продвинулся ход стороны, `0.0..=1.0` — частное `sub_557040`, на которое делит
    /// полоса прогресса оригинала (`HMForm`) по весу дерева.
    /// `1.0` у стороны, которой думать не о чем.
    fn progress(&self) -> f32 {
        1.0
    }

    /// Команда интерфейса «конец хода» доходит до игрока текущей стороны.
    /// Шов порта, а НЕ восстановленный слот vtable: `HumanPlayer` оригинала привязан к кнопке
    /// нижней панели, но через какой вызов — разведка не говорит. По умолчанию команда игнорируется
    /// — кнопка есть только у управляемой человеком стороны.
    fn end_turn(&mut self) {}

    /// Тело с этим номером уничтожено — забыть о нём всё. `{ДИЗ 0x51F5C2..0x51F5CD}` удаление из
    /// реестра обнуляет слот и зовёт удаляющий деструктор, а `{ДИЗ 0x516EB7..0x516ECC}` отдаёт
    /// освободившийся номер следующему телу. У движка забывать нечего — лист дерева держит саму
    /// сущность; у порта место в дереве адресуется НОМЕРОМ, и без этой двери новый жилец слота
    /// получал бы чужой лист. По умолчанию — ничего: человеческая сторона состояния по телам не
    /// держит.
    fn forget_body(&mut self, _body: usize) {}

    /// Состояние стороны для строки `STALL`/«бюджет кадров»: кто держит ход и в каком состоянии узел. У человеческой пусто.
    fn stall_report(&self) -> String {
        String::new()
    }

    /// Полный снимок стороны для отладочного порта (команда `ai`). У человеческой пусто.
    fn debug_report(&self) -> String {
        String::new()
    }

    /// Шов проверки: номера тел, за которыми сторона ещё держит лист дерева. У человеческой пусто.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn bodies_with_nodes(&self) -> Vec<usize> {
        Vec::new()
    }
}

/// Сторона, за которую играет человек: заканчивает ход, только когда интерфейс просит.
/// `HumanPlayer` оригинала (vtable `0x693164`); воспроизведён лишь контракт тика — человек сам не
/// «готов», — а не состояние класса.
#[derive(Debug)]
pub struct HumanPlayer {
    side: i32,
    end_turn_requested: bool,
}

impl HumanPlayer {
    #[must_use]
    pub fn new(side: i32) -> Self {
        Self {
            side,
            end_turn_requested: false,
        }
    }
}

impl SidePlayer for HumanPlayer {
    fn side_code(&self) -> i32 {
        self.side
    }

    /// Сообщает о завершении ровно один раз на [`SidePlayer::end_turn`] и потребляет запрос, чтобы
    /// следующий ход той же стороны не закончился от нажатия прошлого хода.
    fn tick(&mut self, _world: &mut dyn AiWorld, done: Option<&mut bool>) {
        if let Some(flag) = done {
            *flag = std::mem::take(&mut self.end_turn_requested);
        }
    }

    fn end_turn(&mut self) {
        self.end_turn_requested = true;
    }
}

/// Сторона компьютера — `ComputerPlayer` оригинала (vtable `0x693190`) и две его стороны,
/// `EnemyPlayer` (`0x6931E0`) и `CivilianPlayer` (`0x6931B0`). Держит дерево поведения.
/// `sub_557040` делает ход компьютерной стороны одним тиком корня дерева — [`AiSide::tick`];
/// возвращаемая доля — числитель полосы прогресса ([`SidePlayer::progress`]). Путь вне боя идёт из
/// дерева, а не по короткому пути: заметка `0x59CCE0` — лист объявляет ход отыгранным и возвращает
/// `1.0`, когда `sub_5C3800` говорит «боя нет» ([`crate::logic::ai_turn`]).
#[derive(Debug)]
pub struct ComputerPlayer {
    side: i32,
    ai: AiSide,
    progress: f32,
}

impl ComputerPlayer {
    #[must_use]
    pub fn new(side: i32) -> Self {
        Self {
            side,
            ai: AiSide::new(side),
            progress: 1.0,
        }
    }
}

impl SidePlayer for ComputerPlayer {
    fn side_code(&self) -> i32 {
        self.side
    }

    /// Один тик корня дерева (`sub_557040`).
    /// Не текущая сторона тикается с `None` и НЕ думает: оригинал её тоже тикает, но в дерево
    /// входит только сторона, чей ход.
    fn tick(&mut self, world: &mut dyn AiWorld, done: Option<&mut bool>) {
        let Some(flag) = done else {
            return;
        };
        let ticked = self.ai.tick(world);
        // Одна строка переписи на ход, в ПЕРВОМ кадре: в нём все тела ещё держат ход, поэтому счёт
        // описывает всю сторону (живой прогон: сторона из 21 срабатывала дважды, а лог молчал про
        // остальные 19).
        if self.progress < 0.0 {
            let census = ticked.census;
            eprintln!(
                "kdrport ai: side {} turn: {} bodies asked, {} see a target, {} can fire now, \
                 {} unarmed, {} out of move points",
                self.side,
                census.asked,
                census.with_target,
                census.could_fire,
                census.unarmed,
                census.spent_points,
            );
        }
        self.progress = ticked.fraction;
        if ticked.exhausted {
            // Называем тела, не закончившие ход: прежнее сообщение бюджета «это баг» не говорило,
            // чьё это, и стоило живого прогона догадок.
            let holding = self.ai.still_holding();
            eprintln!(
                "kdrport ai: side {} hit the frame budget and gave up the turn -- this is a bug, not a \
                 rule. {} bodies still holding: {:?}",
                self.side,
                ticked.holding,
                holding
                    .iter()
                    .map(|(body, state)| format!("#{body}:{state:?}"))
                    .collect::<Vec<_>>(),
            );
            // Полный снимок в момент срабатывания страховки: сторона, потом мир (активности, очередь актов, окна, занавес).
            eprintln!(
                "kdrport STALL (frame budget) {} | {}",
                self.ai.stall_report(),
                world.diagnostic_snapshot(),
            );
        }
        *flag = ticked.done;
    }

    fn begin_turn(&mut self) {
        self.ai.begin_turn();
        // Отрицательное значение — «этот ход ещё не тикался»; благодаря ему строка переписи
        // срабатывает ровно раз на ход.
        self.progress = -1.0;
    }

    fn progress(&self) -> f32 {
        self.progress.max(0.0)
    }

    fn forget_body(&mut self, body: usize) {
        self.ai.forget_body(body);
    }

    fn bodies_with_nodes(&self) -> Vec<usize> {
        self.ai.bodies_with_nodes()
    }

    fn stall_report(&self) -> String {
        self.ai.stall_report()
    }

    fn debug_report(&self) -> String {
        format!("progress {:.3}; {}", self.progress, self.ai.debug_report())
    }
}

/// Что дал один кадр драйвера, в порядке, в каком оригинал это посылает.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnEvent {
    /// Ход стороны только что начался.
    Started { side: i32 },
    /// Ход стороны только что закончился.
    Ended { side: i32 },
    /// Скриптовое сообщение `game_new_*_turn`, которое оригинал шлёт при смене стороны.
    Message(&'static str),
}

#[derive(Debug)]
pub struct TurnRing {
    slots: [Option<Box<dyn SidePlayer>>; SLOTS],
    current: usize,
}

impl Default for TurnRing {
    fn default() -> Self {
        Self::new()
    }
}

impl TurnRing {
    /// Пустое кольцо, стоящее на часовом [`NO_TURN`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            current: NO_TURN,
        }
    }

    /// Посадить игрока в `slot`. Паника при `slot >= SLOTS`.
    pub fn seat(&mut self, slot: usize, player: Box<dyn SidePlayer>) {
        self.slots[slot] = Some(player);
    }

    /// Слот, чей ход, или [`NO_TURN`] до начала первого хода.
    #[must_use]
    pub fn current(&self) -> usize {
        self.current
    }

    /// Чья очередь — единственное живое состояние кольца, уходящее в сейв (кусок `logic_players`;
    /// сидящие стороны пересобираются входом на уровень, `current` — нет). Шов восстановления [`crate::level::scene::GameScene::apply_loaded`]: значение из [`crate::logic::saves::SaveData`],
    /// `NO_TURN` включительно. Сами стороны не трогаются.
    #[doc(hidden)]
    pub fn restore_current(&mut self, current: usize) {
        self.current = current;
    }

    /// Код стороны в текущем слоте или `None` до первого хода.
    #[must_use]
    pub fn current_side_code(&self) -> Option<i32> {
        if self.current == NO_TURN {
            None
        } else {
            self.side_code_at(self.current)
        }
    }

    /// Передать команду интерфейса «конец хода» тому, кто играет сейчас.
    /// До первого хода и для стороны, игнорирующей команду ([`SidePlayer::end_turn`]), ничего не
    /// делает.
    pub fn end_turn_current(&mut self) {
        if self.current == NO_TURN {
            return;
        }
        if let Some(player) = self.slots[self.current].as_mut() {
            player.end_turn();
        }
    }

    /// Номер слота реестра освободился — сказать об этом КАЖДОЙ стороне.
    /// Всем семи, а не той, чьё тело ушло: [`SidePlayer::side_code`] отвечает за сторону, а к какой
    /// стороне тело было приписано, уже не спросить — тела нет. Дверь [`SidePlayer::forget_body`] у
    /// стороны, не знающей номер, ничего не делает, поэтому широкий обход дешевле и не промахнётся.
    /// Единственный вызывающий — `GameScene::forget_body_number`.
    pub fn forget_body(&mut self, body: usize) {
        for player in self.slots.iter_mut().flatten() {
            player.forget_body(body);
        }
    }

    /// Шов проверки: за какие номера тел стороны ещё держат листья дерева.
    /// Иначе снаружи не видно: `ComputerPlayer::ai` отдаёт дерево, но через `dyn SidePlayer` до
    /// него не добраться, а чинится именно унаследованный лист.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn bodies_with_ai_nodes(&self) -> Vec<usize> {
        let mut bodies: Vec<usize> = self
            .slots
            .iter()
            .flatten()
            .flat_map(|player| player.bodies_with_nodes())
            .collect();
        bodies.sort_unstable();
        bodies.dedup();
        bodies
    }

    /// Код стороны в `slot` или `None` для пустого.
    /// Всё ниже держится на инварианте: [`Self::current`] всегда индексирует ЗАНЯТЫЙ слот (ставится
    /// только в `0` за воротами слота 0 или в слот, который цикл сдвига только что нашёл занятым);
    /// инвариант несёт тип, а не `unwrap`.
    fn side_code_at(&self, slot: usize) -> Option<i32> {
        self.slots[slot].as_ref().map(|player| player.side_code())
    }

    /// Места кольца для отладочного порта (команда `ring`): слот, код стороны, прогресс, метка текущего.
    #[must_use]
    pub fn debug_slots(&self) -> String {
        let mut out = String::new();
        for (slot, player) in self.slots.iter().enumerate() {
            let Some(player) = player else {
                continue;
            };
            let mark = if slot == self.current { ">" } else { " " };
            out.push_str(&format!(
                "{mark}slot {slot}: side {} progress {:.3}\n",
                player.side_code(),
                player.progress()
            ));
        }
        if self.current == NO_TURN {
            out.push_str("first turn not started (NO_TURN)\n");
        }
        out
    }

    /// Снимки всех компьютерных сторон для отладочного порта (команда `ai`).
    #[must_use]
    pub fn debug_ai_report(&self) -> String {
        let mut out = String::new();
        for (slot, player) in self.slots.iter().enumerate() {
            let Some(player) = player else {
                continue;
            };
            let report = player.debug_report();
            if report.is_empty() {
                out.push_str(&format!(
                    "slot {slot}: side {} (human)\n",
                    player.side_code()
                ));
            } else {
                out.push_str(&format!("slot {slot}: {report}"));
            }
        }
        out
    }

    /// Снимок стороны, чей ход ([`SidePlayer::stall_report`]); пусто до первого хода.
    #[must_use]
    pub fn current_stall_report(&self) -> String {
        if self.current == NO_TURN {
            return String::new();
        }
        self.slots[self.current]
            .as_ref()
            .map(|player| player.stall_report())
            .unwrap_or_default()
    }

    /// Прогресс стороны, чей ход, — [`SidePlayer::progress`]; `None` до первого хода.
    #[must_use]
    pub fn current_progress(&self) -> Option<f32> {
        if self.current == NO_TURN {
            return None;
        }
        self.slots[self.current]
            .as_ref()
            .map(|player| player.progress())
    }

    /// Один кадр драйвера; возвращает порождённые события по порядку.
    #[must_use]
    pub fn frame(
        &mut self,
        world: &mut dyn AiWorld,
        out_of_combat_player_keeps_turn: bool,
    ) -> Vec<TurnEvent> {
        let mut events = Vec::new();

        // ворота на слоте 0: пустой останавливает весь драйвер, что бы ни держали поздние слоты
        let Some(slot_zero_side) = self.side_code_at(0) else {
            return events;
        };

        // ветка часового: первый ход начинается, в этом кадре никто не тикается
        if self.current == NO_TURN {
            self.current = 0;
            if let Some(player) = self.slots[0].as_mut() {
                player.begin_turn();
            }
            events.push(TurnEvent::Started {
                side: slot_zero_side,
            });
            return events;
        }

        // тик не текущих слотов с `None`
        for i in 0..SLOTS {
            if i != self.current {
                if let Some(player) = self.slots[i].as_mut() {
                    player.tick(world, None);
                }
            }
        }

        // тик текущего слота с `Some` и чтение, закончила ли сторона
        let mut done = false;
        if let Some(player) = self.slots[self.current].as_mut() {
            player.tick(world, Some(&mut done));
        }

        if !done {
            return events;
        }

        // ход текущей стороны закончился
        let Some(side) = self.side_code_at(self.current) else {
            return events;
        };
        events.push(TurnEvent::Ended { side });

        // вне боя игрок держит ход: ни сдвига, ни сообщения, но событие «начал» ниже всё равно
        // срабатывает для той же стороны
        if !(out_of_combat_player_keeps_turn && side == PLAYER_SIDE_CODE) {
            // сдвиг к следующему занятому слоту; минимум на шаг, поэтому единственный игрок
            // возвращает ход себе
            for step in 1..=SLOTS {
                let candidate = (self.current + step) % SLOTS;
                if self.slots[candidate].is_some() {
                    self.current = candidate;
                    break;
                }
            }

            // скриптовое сообщение по коду новой стороны; любой другой код не шлёт ничего
            match self.side_code_at(self.current) {
                Some(2) => events.push(TurnEvent::Message("game_new_enemy_turn")),
                Some(PLAYER_SIDE_CODE) => events.push(TurnEvent::Message("game_new_turn")),
                Some(8) => events.push(TurnEvent::Message("game_new_neutral_turn")),
                _ => {}
            }
        }

        if let Some(new_side) = self.side_code_at(self.current) {
            // Стороне, которая сейчас сыграет, состояние хода сбрасывается ДО события `Started`,
            // чтобы слушатель, реагирующий на событие (пополнение очков), не был откатан поздним
            // сбросом.
            if let Some(player) = self.slots[self.current].as_mut() {
                player.begin_turn();
            }
            events.push(TurnEvent::Started { side: new_side });
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Debug, Default, PartialEq, Eq)]
    struct Log {
        none_ticks: u32,
        some_ticks: u32,
    }

    #[derive(Debug)]
    struct Fake {
        side: i32,
        reports_done: bool,
        log: Rc<RefCell<Log>>,
    }

    /// Кольцо водит МИР, на который само не смотрит: тесты про драйвер, мир ничего не отвечает и не пишет.
    #[derive(Debug, Default)]
    struct NoWorld;

    impl AiWorld for NoWorld {
        fn in_combat(&self) -> bool {
            false
        }
        fn side_bodies(&self, _side_code: i32) -> Vec<usize> {
            Vec::new()
        }
        fn sense(&self, _body: usize) -> crate::logic::ai_turn::Sensed {
            crate::logic::ai_turn::Sensed::default()
        }
        fn fire(&mut self, _body: usize, _target: usize) -> bool {
            false
        }
        fn approach(&mut self, _body: usize, _target: usize) -> bool {
            false
        }
        fn turn_toward(&mut self, _body: usize, _target: usize) -> bool {
            false
        }
        fn sweep_turn(&mut self, _body: usize, _leg: u32) -> bool {
            false
        }
        fn flee(&mut self, _body: usize, _from: usize) -> bool {
            false
        }
        fn body_hex(&self, _body: usize) -> Option<usize> {
            None
        }
        fn patrol_draw(&mut self, _body: usize) -> Option<usize> {
            None
        }
        fn patrol_walk(&mut self, _body: usize, _target: usize) -> bool {
            false
        }
    }

    impl SidePlayer for Fake {
        fn side_code(&self) -> i32 {
            self.side
        }
        fn tick(&mut self, _world: &mut dyn AiWorld, done: Option<&mut bool>) {
            match done {
                None => self.log.borrow_mut().none_ticks += 1,
                Some(flag) => {
                    self.log.borrow_mut().some_ticks += 1;
                    *flag = self.reports_done;
                }
            }
        }
    }

    fn fake(side: i32, reports_done: bool) -> (Box<dyn SidePlayer>, Rc<RefCell<Log>>) {
        let log = Rc::new(RefCell::new(Log::default()));
        let player = Fake {
            side,
            reports_done,
            log: Rc::clone(&log),
        };
        (Box::new(player), log)
    }

    #[test]
    fn empty_ring() {
        let mut ring = TurnRing::new();
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), NO_TURN);
    }

    #[test]
    fn gate_on_slot_zero() {
        let (p1, log1) = fake(2, false);
        let mut ring = TurnRing::new();
        ring.seat(1, p1);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), NO_TURN);
        assert_eq!(log1.borrow().none_ticks, 0);
        assert_eq!(log1.borrow().some_ticks, 0);
    }

    #[test]
    fn sentinel_branch_starts_slot_zero() {
        let (p0, log0) = fake(4, false);
        let (p1, log1) = fake(2, false);
        let (p2, log2) = fake(8, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        ring.seat(2, p2);

        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![TurnEvent::Started { side: 4 }]);
        assert_eq!(ring.current(), 0);
        assert_eq!(log0.borrow().none_ticks, 0);
        assert_eq!(log0.borrow().some_ticks, 0);
        assert_eq!(log1.borrow().none_ticks, 0);
        assert_eq!(log1.borrow().some_ticks, 0);
        assert_eq!(log2.borrow().none_ticks, 0);
        assert_eq!(log2.borrow().some_ticks, 0);
    }

    #[test]
    fn non_current_tick_none_current_tick_some() {
        let (p0, log0) = fake(4, false);
        let (p1, log1) = fake(2, false);
        let (p2, log2) = fake(8, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        ring.seat(2, p2);

        // frame 1 -- sentinel branch
        let _ = ring.frame(&mut NoWorld, false);
        // frame 2 -- tick loop
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(log0.borrow().some_ticks, 1);
        assert_eq!(log0.borrow().none_ticks, 0);
        assert_eq!(log1.borrow().none_ticks, 1);
        assert_eq!(log1.borrow().some_ticks, 0);
        assert_eq!(log2.borrow().none_ticks, 1);
        assert_eq!(log2.borrow().some_ticks, 0);
    }

    #[test]
    fn not_done_no_events_no_move() {
        let (p0, _log0) = fake(4, false);
        let (p1, _log1) = fake(2, false);
        let (p2, _log2) = fake(8, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        ring.seat(2, p2);

        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), 0);
    }

    #[test]
    fn done_advances_and_skips_empty() {
        let (p0, _log0) = fake(4, true);
        let (p3, _log3) = fake(2, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(3, p3);

        // frame 1 -- sentinel
        let _ = ring.frame(&mut NoWorld, false);
        // frame 2 -- done triggers advance
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 4 },
                TurnEvent::Message("game_new_enemy_turn"),
                TurnEvent::Started { side: 2 },
            ]
        );
        assert_eq!(ring.current(), 3);
    }

    #[test]
    fn message_matches_side_code() {
        // code 2
        {
            let (p0, _l0) = fake(4, true);
            let (p1, _l1) = fake(2, false);
            let mut ring = TurnRing::new();
            ring.seat(0, p0);
            ring.seat(1, p1);
            let _ = ring.frame(&mut NoWorld, false);
            let events = ring.frame(&mut NoWorld, false);
            assert_eq!(
                events,
                vec![
                    TurnEvent::Ended { side: 4 },
                    TurnEvent::Message("game_new_enemy_turn"),
                    TurnEvent::Started { side: 2 },
                ]
            );
        }
        // code 4
        {
            let (p0, _l0) = fake(4, true);
            let (p1, _l1) = fake(4, false);
            let mut ring = TurnRing::new();
            ring.seat(0, p0);
            ring.seat(1, p1);
            let _ = ring.frame(&mut NoWorld, false);
            let events = ring.frame(&mut NoWorld, false);
            assert_eq!(
                events,
                vec![
                    TurnEvent::Ended { side: 4 },
                    TurnEvent::Message("game_new_turn"),
                    TurnEvent::Started { side: 4 },
                ]
            );
        }
        // code 8
        {
            let (p0, _l0) = fake(4, true);
            let (p1, _l1) = fake(8, false);
            let mut ring = TurnRing::new();
            ring.seat(0, p0);
            ring.seat(1, p1);
            let _ = ring.frame(&mut NoWorld, false);
            let events = ring.frame(&mut NoWorld, false);
            assert_eq!(
                events,
                vec![
                    TurnEvent::Ended { side: 4 },
                    TurnEvent::Message("game_new_neutral_turn"),
                    TurnEvent::Started { side: 8 },
                ]
            );
        }
    }

    #[test]
    fn unknown_side_code_no_message() {
        let (p0, _l0) = fake(4, true);
        let (p1, _l1) = fake(1, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![TurnEvent::Ended { side: 4 }, TurnEvent::Started { side: 1 },]
        );
        assert!(!events.iter().any(|e| matches!(e, TurnEvent::Message(_))));
    }

    #[test]
    fn out_of_combat_player_keeps_turn() {
        let (p0, _l0) = fake(4, true);
        let (p1, _l1) = fake(2, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, true);
        assert_eq!(
            events,
            vec![TurnEvent::Ended { side: 4 }, TurnEvent::Started { side: 4 },]
        );
        assert_eq!(ring.current(), 0);
    }

    #[test]
    fn out_of_combat_enemy_passes_turn() {
        let (p0, _l0) = fake(2, true);
        let (p1, _l1) = fake(4, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, true);
        assert_eq!(ring.current(), 1);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 2 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
    }

    #[test]
    fn in_combat_player_passes_turn() {
        let (p0, _l0) = fake(4, true);
        let (p1, _l1) = fake(2, false);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(1, p1);
        let _ = ring.frame(&mut NoWorld, false);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 1);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 4 },
                TurnEvent::Message("game_new_enemy_turn"),
                TurnEvent::Started { side: 2 },
            ]
        );
    }

    #[test]
    fn wraps_from_last_slot_to_zero() {
        let (p0, _l0) = fake(4, true);
        let (p6, _l6) = fake(2, true);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        ring.seat(6, p6);
        // frame 1 -- sentinel -> current = 0
        let _ = ring.frame(&mut NoWorld, false);
        // frame 2 -- slot 0 done -> current = 6
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 6);
        // frame 3 -- slot 6 done -> current = 0
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 2 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
    }

    #[test]
    fn human_player_holds_the_turn_until_the_interface_asks() {
        let mut ring = TurnRing::new();
        ring.seat(0, Box::new(HumanPlayer::new(4)));
        ring.seat(1, Box::new(ComputerPlayer::new(2)));
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);

        // -- a frame with no request at all: the human side does not end its own turn
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), 0);

        ring.end_turn_current();
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 4 },
                TurnEvent::Message("game_new_enemy_turn"),
                TurnEvent::Started { side: 2 },
            ]
        );
        assert_eq!(ring.current(), 1);
    }

    #[test]
    fn the_end_turn_request_is_consumed_not_sticky() {
        let mut ring = TurnRing::new();
        ring.seat(0, Box::new(HumanPlayer::new(4)));
        ring.seat(1, Box::new(ComputerPlayer::new(2)));
        let _ = ring.frame(&mut NoWorld, false);
        ring.end_turn_current();
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 1);

        // -- the computer side finishes in the very next frame and the turn comes back
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 2 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
        assert_eq!(ring.current(), 0);

        // -- and the human's turn does NOT end on the previous turn's button press
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), 0);
    }

    #[test]
    fn computer_player_finishes_in_one_frame() {
        let mut ring = TurnRing::new();
        ring.seat(0, Box::new(ComputerPlayer::new(2)));
        ring.seat(1, Box::new(HumanPlayer::new(4)));
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 2 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
        assert_eq!(ring.current(), 1);
    }

    #[test]
    fn end_turn_before_the_first_turn_is_ignored() {
        let mut ring = TurnRing::new();
        ring.seat(0, Box::new(HumanPlayer::new(4)));
        assert_eq!(ring.current_side_code(), None);
        ring.end_turn_current();
        // -- the sentinel frame starts slot 0 and ticks nobody, so the ignored request cannot
        //    surface here either
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![TurnEvent::Started { side: 4 }]);
        assert_eq!(ring.current_side_code(), Some(4));
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(events, vec![]);
        assert_eq!(ring.current(), 0);
    }

    #[test]
    fn single_player_returns_to_self() {
        let (p0, _l0) = fake(4, true);
        let mut ring = TurnRing::new();
        ring.seat(0, p0);
        // frame 1 -- sentinel
        let _ = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);
        // frame 2 -- done -> advance wraps to 0
        let events = ring.frame(&mut NoWorld, false);
        assert_eq!(ring.current(), 0);
        assert_eq!(
            events,
            vec![
                TurnEvent::Ended { side: 4 },
                TurnEvent::Message("game_new_turn"),
                TurnEvent::Started { side: 4 },
            ]
        );
    }
}
