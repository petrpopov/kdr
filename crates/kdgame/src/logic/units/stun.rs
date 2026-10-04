//! Шок и электричество на теле: очки хода и канал точности, не HP.
//!
//! `sub_5844B0` (тип 2 и 4) пишет урон не в пул здоровья: шок снимает очки хода (`sub_518DF0`) и копит перенос штрафа (`sub_514350` → `sub_5147A0(3, ..)`, поля `person+0xE8..`), электричество снимает канал точности (`sub_518C80`) и копит очередь возврата (`person+0xD0..`).
//! Начало хода (`sub_530710`) читает очереди и сдвигает кольцо (`sub_51FED0`): значение по одному слоту за ход.

use super::placement::PopulationPlacement;
use crate::logic::movepoints::spend_mp;
use serde::{Deserialize, Serialize};

/// Хвосты очередей шока и электричества тела (вторые и третьи слоты колец `sub_51FED0`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StunQueues {
    /// Слоты `person+0xEC`/`+0xF0`: сколько штрафа очков хода остаётся на второй и третий ход после текущего (`+0xE8` — [`PopulationPlacement::mp_correction`]).
    pub mp_tail: [i32; 2],
    /// Снятое электричеством с канала `A[10]`, ещё не возвращённое (`sub_518C80` с минусом); бег — отдельный долг [`PopulationPlacement::run_accuracy_debt`].
    pub accuracy_loss: i32,
    /// Кольцо `person+0xD0..0xD8`: очередь возврата точности, треть за слот.
    pub accuracy_queue: [i32; 3],
    /// `person+0x104` (`H[65]`): голова очереди прошлого сдвига, возвращается каналу в начале ближайшего хода.
    pub accuracy_snapshot: i32,
}

/// Три доли числа `v`, как делит `sub_514350`/`sub_5147A0`: `v/3`, и остаток раздаётся на второй и третий слот.
fn thirds(v: i32) -> [i32; 3] {
    let base = v / 3;
    let rest = v % 3;
    [base, base + i32::from(rest > 1), base + i32::from(rest > 0)]
}

impl PopulationPlacement {
    /// Шок `amount` (после сопротивления) по телу {ПСК sub_5844B0 case 2}: перенос штрафа на ходы вперёд (`sub_5147A0`, потолок — очки хода начала хода минус уже висящий штраф) и немедленное снятие очков (`sub_518DF0`, боевой сторож `spend_mp`).
    /// Телу без очков хода (машина, торговец) порт очков не ведёт, и шок для него ничего не делает {ВЫВ}.
    pub fn take_shock(&mut self, amount: i32, in_combat: bool) {
        let (Some(movement), Some(mp)) = (self.movement.as_ref(), self.current_mp) else {
            return;
        };
        if amount > 0 {
            let cap = movement.turn_start_mp - self.mp_correction;
            let carried = amount.min(cap);
            if carried > 0 {
                let [_, second, third] = thirds(carried);
                self.mp_correction += carried;
                self.stun.mp_tail[0] += second + third;
                self.stun.mp_tail[1] += third;
            }
        }
        self.current_mp = Some(spend_mp(mp, amount, in_combat));
    }

    /// Электричество `amount` (после сопротивления) по телу {ПСК sub_5844B0 case 4}: очередь возврата точности (`sub_514350`, потолок — действующая точность) и немедленное снятие с канала (`sub_518C80`, только в бою, не ниже нуля).
    /// Канал ловкости `pool+13` (`sub_518CE0`) порт не ведёт: ловкость на листе — база плюс прокачка, и ничто в игре её не читает {ВЫВ}. Отрицательное (сопротивление выше 100) возвращает снятое.
    pub fn take_electric(&mut self, amount: i32, in_combat: bool) {
        if self.accuracy.is_none() {
            return;
        }
        if amount > 0 {
            let carried = amount.min(self.effective_accuracy() as i32);
            if carried > 0 {
                let parts = thirds(carried);
                for (slot, part) in self.stun.accuracy_queue.iter_mut().zip(parts) {
                    *slot += part;
                }
            }
        }
        if !in_combat || amount == 0 {
            return;
        }
        if amount > 0 {
            let channel = self.effective_accuracy().max(0.0) as i32;
            self.stun.accuracy_loss += amount.min(channel);
        } else {
            self.stun.accuracy_loss -= (-amount).min(self.stun.accuracy_loss);
        }
    }

    /// Чтение очереди электричества в начале хода (`sub_530710` шаг 2, `H[65]`): каналу возвращается голова прошлого сдвига.
    pub fn recover_electric(&mut self) -> i32 {
        let back = self
            .stun
            .accuracy_snapshot
            .min(self.stun.accuracy_loss)
            .max(0);
        self.stun.accuracy_loss -= back;
        back
    }

    /// Сдвиг колец в конце обработчика начала хода (`sub_51FED0`): голова очереди точности уходит в снимок, штраф очков хода сдвигается на слот.
    pub fn shift_stun_queues(&mut self) {
        let queue = self.stun.accuracy_queue;
        self.stun.accuracy_snapshot = queue[0];
        self.stun.accuracy_queue = [queue[1], queue[2], 0];
        self.mp_correction = self.stun.mp_tail[0];
        self.stun.mp_tail = [self.stun.mp_tail[1], 0];
    }
}
