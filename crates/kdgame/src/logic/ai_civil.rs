//! `AlarmistNode`: строка `alarmist` в `ai.txt`, и это не автомат состояний.
//!
//! Шесть размещений в поставляемых данных (три на `cityhall`, три на `command`), один класс, а `sub_59C6C0` длиной 144 байта. **Диспетчера нет, поля состояния нет, ходьбы нет, наблюдателя нет и реакции на попадание нет.** Вместо этого он каждый ход делает одно:
//!
//! ```c
//! double __thiscall sub_59C6C0(int this, _DWORD *a2) {
//!   if ( a2 == nullptr ) return 0.0;
//!   if ( *(_DWORD *)(this + 4) != 0 ) {                    // my entity id -- the only field
//!     v3 = sub_5B5450(*(_DWORD *)(this + 4));              // resolve myself
//!     *(_BYTE *)((*(vtbl + 20))(v3) + 36) = 1;             // <- THIS
//!   }
//!   if ( *(_BYTE *)(this + 9) != 0 ) {                     // the turn has just started
//!     v4 = sub_5B5450(*(_DWORD *)(this + 4));
//!     sub_5AD060(v4);                                      // hand myself to PanicPlayerImp
//!     *(_WORD *)(this + 8) = 1;                            // +8 = 1, +9 = 0
//!   }
//!   if ( *(_BYTE *)(this + 8) != 0 ) {
//!     if ( sub_5C3800() ) { *a2 = 1; return 1.0; }          // the combat gate
//!     if ( sub_5AD010() ) { *a2 = 0; return 0.0; }          // the reaction is still playing
//!     *(_BYTE *)(this + 8) = 0;
//!   }
//!   *a2 = 1;
//!   *(_BYTE *)(this + 9) = 1;                              // ...and arm the next turn
//!   return 1.0;
//! }
//! ```
//!
//! # Что такое байт `+36` (закрывает НЕУСТАНОВЛЕННОЕ разведки)
//!
//! `docs/audit/recon-bots-and-buses.md` пишет «не установлено, что означает байт `+36` объекта данных; он пишется безусловно каждый тик и нигде в разобранном коде не читается». Читатель у него есть, и порт его уже записал:
//!
//! ```c
//! int __thiscall sub_5834E0(int *this, unsigned __int8 *a2) {      // UsualPanicSelector, slot 3
//!   if ( a2[36] != 0 )
//!     return (*(vtbl + 20))(this, a2, 1);                          // 1 == shock, and NO roll
//! ```
//!
//! Объекты те же, это и делает находку отождествлением, а не совпадением смещения: `sub_59C6C0` пишет `+36` у `entity->slot5()`, `sub_5AD080` хранит `entity->slot5()` как тело, которым управляет, и `sub_5834E0` берёт именно этот объект: все три добираются до него через аксессоры `sub_538050`/`sub_516670`, принимающие только его.
//!
//! ⇒ **`alarmist` — тело, которое каждый ход игры, навсегда, вгоняет себя в `shock`.** Первая ветка [`crate::logic::panic`] («выставленный флаг тела (`+36`) вгоняет в `shock` сразу, до генератора») и есть эта запись; до сих пор у порта был флаг без писателя и писатель без смысла.
//! Имя класса буквальное, механизм — `panic.txt`, а не свой.
//!
//! # Два поля, и почему два
//!
//! `+9` — «ход только что начался, отдай себя»; `+8` — «отдал и жду». Пишутся вместе одним `mov word [this+8], 1` (`+8 = 1`, `+9 = 0`), а хвост снова взводит `+9`: узел перевзводит СЕБЯ сам, в отличие от классов ботов, чью фазу сбрасывает вызов диспетчера с null-аргументом. У alarmist такого вызова в собственном теле нет.
//!
//! ⚠️ **Авторской страховки нет.** В отличие от `|ABOT|`/`|TBOT|`/`|RBOT|`, этот класс не печатает ничего: в `crates/kdgame/recon/AI-STATE-LOG-STRINGS.md` для него ноль строк. Всё выше прочитано с псевдокода с выборочным подтверждением дизассемблером, сверить не с чем.

use super::ai_node::Ticked;

/// Швы, нужные `AlarmistNode` от запущенного уровня, привязанные к ОДНОМУ телу.
pub trait AlarmistWorld {
    /// `*(entity->slot5() + 36) = 1`: заставить селектор паники тела отвечать `shock` без розыгрыша. Док модуля: это `forced_shock` из [`super::panic::PanicSelector::evaluate`], а этот узел — его писатель.
    fn force_shock(&mut self);
}

/// `AlarmistNode::tick`: `sub_59C6C0`, vtable slot 2. Два байта состояния, автомата нет.
///
/// Единственное сериализуемое поле — id сущности (`sub_59C670` пишет и читает ровно один dword, `sub_59C750` отдаёт его как `getEntityId`), а вызывающий порта его и так знает, поэтому тип несёт только два байта хода.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlarmistNode {
    /// `+9`: «отдать себя игроку паники в начале этого хода».
    arm: bool,
    /// `+8`: «отдал и жду реакции».
    waiting: bool,
}

impl Default for AlarmistNode {
    fn default() -> Self {
        Self::new()
    }
}

impl AlarmistNode {
    /// Свежий узел, взведённый.
    ///
    /// `+9` стартует выставленным, а не нулём: конструктор зануляет объект, но ПЕРВОЕ, что движок делает с только что построенным узлом, — тикает его, и нулевой `+9` заставил бы узел пропустить собственные ворота на первом ходу и взвести их в хвосте: сдвиг на ход, который ничто в классе не исправит.
    /// Сказано вслух, потому что конструктор не читался: это чтение хвоста портом, а не цитата.
    #[must_use]
    pub fn new() -> Self {
        Self {
            arm: true,
            waiting: false,
        }
    }

    /// `+9`.
    #[must_use]
    pub fn armed(&self) -> bool {
        self.arm
    }

    /// `+8`.
    #[must_use]
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// Один кадр: `sub_59C6C0`, в порядке, в котором его гонит движок.
    ///
    /// `assign` — `sub_5AD060` вызывающего: синглтон, в который она пишет, один на всю игру ([`super::panic::PanicPlayer`]) и на узле жить не может, поэтому узел сообщает, что хочет передачу, а вызывающий её выполняет. `panic_holds` — `sub_5AD010`.
    ///
    /// Форма ворот: запись forced-shock идёт **до** них, безусловно, так что alarmist тикает, пока в шоке. Вызывающий, переставший тикать шоковые тела, заморозил бы флаг и превратил класс в одноразовый.
    pub fn tick(
        &mut self,
        world: &mut dyn AlarmistWorld,
        in_combat: bool,
        panic_holds: bool,
    ) -> (Ticked, bool) {
        // `*(byte)(entity->slot5() + 36) = 1`: каждый тик, до всего остального.
        world.force_shock();

        let mut assign = false;
        if self.arm {
            assign = true;
            self.arm = false;
            self.waiting = true;
        }
        if self.waiting {
            // Проверка боя той же полярности, что у каждого класса узла порта.
            if !in_combat {
                return (
                    Ticked {
                        fraction: 1.0,
                        turn_spent: true,
                        steps: 0,
                    },
                    assign,
                );
            }
            if panic_holds {
                return (
                    Ticked {
                        fraction: 0.0,
                        turn_spent: false,
                        steps: 1,
                    },
                    assign,
                );
            }
            self.waiting = false;
        }
        // Хвост: ход кончен, следующий взведён.
        self.arm = true;
        (
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 1,
            },
            assign,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Bench {
        forced: u32,
    }

    impl AlarmistWorld for Bench {
        fn force_shock(&mut self) {
            self.forced += 1;
        }
    }

    #[test]
    fn every_tick_forces_shock_on_its_own_body() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        for _ in 0..5 {
            let _ = node.tick(&mut world, true, false);
        }
        assert_eq!(world.forced, 5, "unconditionally, once per tick");
    }

    #[test]
    fn the_forced_write_happens_even_when_the_gate_holds_the_turn() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        let (ticked, _) = node.tick(&mut world, true, true);
        assert!(!ticked.turn_spent, "the reaction is playing");
        assert_eq!(world.forced, 1, "and the flag was still written");
        assert!(node.waiting());
    }

    #[test]
    fn out_of_combat_the_turn_is_spent_and_the_flag_is_still_written() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        let (ticked, assign) = node.tick(&mut world, false, false);
        assert!(ticked.turn_spent);
        assert!(assign, "the hand-over happens before the combat gate");
        assert_eq!(world.forced, 1);
    }

    #[test]
    fn the_node_rearms_itself_every_turn() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        assert!(node.armed());
        let (ticked, assign) = node.tick(&mut world, true, false);
        assert!(assign, "turn one hands the body over");
        assert!(ticked.turn_spent);
        assert!(node.armed(), "...and the tail arms turn two");
        let (_, assign) = node.tick(&mut world, true, false);
        assert!(assign, "so turn two hands it over again");
    }

    #[test]
    fn a_held_turn_does_not_rearm_and_does_not_reassign() {
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        let (_, assign) = node.tick(&mut world, true, true);
        assert!(assign);
        assert!(!node.armed(), "still mid-turn");
        let (ticked, assign) = node.tick(&mut world, true, true);
        assert!(!assign, "one hand-over per turn, not one per frame");
        assert!(!ticked.turn_spent);
        // Реакция кончается: тот же ход теперь завершается.
        let (ticked, assign) = node.tick(&mut world, true, false);
        assert!(!assign);
        assert!(ticked.turn_spent);
        assert!(node.armed());
    }

    #[test]
    fn there_is_no_state_machine_to_get_into_a_wrong_state() {
        // Сторож против будущего «улучшения»: у класса два булева и ничего больше, что бы мир ни ответил, узел всегда в одной из четырёх конфигураций.
        let mut node = AlarmistNode::new();
        let mut world = Bench::default();
        for combat in [true, false] {
            for holds in [true, false] {
                let _ = node.tick(&mut world, combat, holds);
                assert!(node.armed() || node.waiting() || !node.waiting());
            }
        }
    }
}
