//! YOLO «извлечение имплантов с последствиями»: что остаётся на теле после того, как имплант вынули.
//!
//! {ДИЗ решение порта} У оригинала вынутого импланта последствий нет: бонус, записанный писателем `sub_516CD0` при установке, обратным писателем не откатывается (см. [`PopulationPlacement::receive_implant_bonus`]), поэтому вынутый имплант продолжает действовать. Это — функция YOLO, оригинала у неё нет.
//!
//! # Как считается
//!
//! Имплант даёт каналу прибавку `X` ([`crate::logic::implants::effect_channel`], `equipment.txt` `basic_effect`). При извлечении:
//! 1. прибавка снимается тем же писателем канала (`receive_implant_bonus(канал, −X)`) — канал возвращается к исходному;
//! 2. тело остаётся без хода до конца текущего хода ([`PopulationPlacement::implant_shock`]);
//! 3. затем ровно три хода владельца канал лежит НИЖЕ исходного на `X`, на `2X/3`, на `X/3` (линейное восстановление к исходному; округление к ближайшему целому, [`penalty_at`]); на четвёртом ходу штраф ноль, запись снимается.
//!
//! Штраф накладывается и снимается разностями через тот же писатель, что устанавливает прибавку, поэтому лист персонажа, выстрел и сопротивления читают его без отдельного пути.
//! Регенерация (`health`) штрафа не получает: ниже исходного канал регенерации — это урон каждый ход, а не «ослабленная характеристика»; снимается только прибавка.
use super::implants::EffectChannel;
use super::placement::PopulationPlacement;
use serde::{Deserialize, Serialize};

/// Сколько ходов владельца держится штраф после хода извлечения.
pub const FADE_TURNS: u8 = 3;

/// Вне боя ходов может не быть: штраф спадает на ступень каждые столько игровых секунд (решение владельца 2026-10-11).
pub const PEACE_STEP_SECONDS: f32 = 10.0;

/// Незавершённый штраф одного вынутого импланта; едет в JSON-сейв вместе с телом.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImplantFade {
    /// Канал, который поднимал имплант.
    pub channel: EffectChannel,
    /// Прибавка импланта `X` (знак как в `equipment.txt`).
    pub amount: i32,
    /// `0` — ход извлечения (штрафа ещё нет), `1..=3` — ход штрафа по порядку; на `4` запись снимается.
    pub stage: u8,
}

/// Штраф канала на ходу `stage` (1..=3): `X`, `2X/3`, `X/3` с округлением к ближайшему; вне диапазона — 0.
#[must_use]
pub fn penalty_at(amount: i32, stage: u8) -> i32 {
    let left = i64::from(FADE_TURNS) + 1 - i64::from(stage);
    if !(1..=i64::from(FADE_TURNS)).contains(&left) {
        return 0;
    }
    let scaled = i64::from(amount) * left;
    let thirds = i64::from(FADE_TURNS);
    // Округление к ближайшему, половинки от нуля.
    let rounded = (scaled.abs() * 2 + thirds) / (thirds * 2);
    (rounded * scaled.signum()) as i32
}

impl PopulationPlacement {
    /// Извлечение импланта (YOLO): снять прибавку, обездвижить до конца хода, поставить запись о штрафе. Регенерация штрафа не имеет (см. док модуля), прибавка с неё всё равно снимается.
    pub fn extract_implant(&mut self, channel: EffectChannel, amount: i32) {
        self.receive_implant_bonus(channel, -amount);
        self.implant_shock = true;
        if channel != EffectChannel::Regeneration && amount != 0 {
            self.implant_fades.push(ImplantFade {
                channel,
                amount,
                stage: 0,
            });
        }
    }

    /// Начало хода владельца (YOLO): снимает обездвиживание хода извлечения и двигает штрафы на шаг. Вернуть `true`, если что-то изменилось.
    pub fn advance_implant_fades(&mut self) -> bool {
        let mut changed = std::mem::take(&mut self.implant_shock);
        let fades = std::mem::take(&mut self.implant_fades);
        let mut kept = Vec::with_capacity(fades.len());
        for mut fade in fades {
            let before = penalty_at(fade.amount, fade.stage);
            fade.stage += 1;
            let after = penalty_at(fade.amount, fade.stage);
            // Канал уже стоит на «−before»; довести до «−after».
            self.receive_implant_bonus(fade.channel, before - after);
            changed = true;
            if fade.stage <= FADE_TURNS {
                kept.push(fade);
            }
        }
        self.implant_fades = kept;
        changed
    }

    /// Сколько ходов владельца ещё держится штраф (самый долгий из записей), для подсказки; `0` — штрафа нет.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn implant_fade_turns_left(&self) -> u8 {
        self.implant_fades
            .iter()
            .map(|fade| (FADE_TURNS + 1).saturating_sub(fade.stage))
            .max()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_penalty_is_x_then_two_thirds_then_one_third_then_nothing() {
        assert_eq!(
            [0, 1, 2, 3, 4].map(|stage| penalty_at(45, stage)),
            [0, 45, 30, 15, 0]
        );
        assert_eq!([1, 2, 3].map(|stage| penalty_at(10, stage)), [10, 7, 3]);
        assert_eq!([1, 2, 3].map(|stage| penalty_at(-10, stage)), [-10, -7, -3]);
    }
}
