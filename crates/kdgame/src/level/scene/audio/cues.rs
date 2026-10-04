//! Звук: сигналы логики и подбора.

use crate::level::scene::*;

impl GameScene {
    /// ≙ `sub_558BF0(sys_name)` от лица сцены: адресация по ИМЕНИ (как читатель `sub_557790` ищет строку в статической таблице), игра — 2D-oneshot в `logic_2d`.
    pub(in crate::level::scene) fn play_logic_cue(&mut self, cue: &str) {
        crate::logic::logic_sounds::play(&mut self.audio.sound, &self.voices.logic_sounds, cue);
    }

    /// ≙ `sub_514190`, `{ДИЗ 0x5141EA}`: cue 25 (`levelup`) звучит ВНУТРИ узла начисления опыта в момент фиксации нового уровня. Узел порта чист ([`crate::logic::experience::Experience::give`]), поэтому КАЖДЫЙ `give`, ответивший `Some`, обязан сыграть звук — все шесть сценовых мест зовут этот хелпер.
    /// Узел шлёт и код `0x32` владельцу опыта (`{ДИЗ sub_514190: push 0x32}`, ПЕРЕД cue 25): тело говорит `levelup` из своего банка. `body` — владелец опыта.
    pub(in crate::level::scene) fn play_levelup_if_raised(
        &mut self,
        body: usize,
        raised: Option<(i32, i32)>,
    ) {
        if raised.is_some() {
            self.dispatch_entity_event(body, EntityEvent::LEVELED_UP, EventArg::None);
            self.play_logic_cue(crate::logic::logic_sounds::CUE_LEVELUP);
        }
    }

    /// ≙ `UsualSoundDecorator::Take` `sub_5B10B0`: звук пары источника, только если внутренний `Take` удался.
    pub(in crate::level::scene) fn play_take_cue(
        &mut self,
        def: crate::logic::slots::StrategyDef,
        outcome: &crate::logic::slot_drag::TakeOutcome,
    ) {
        let variant =
            crate::logic::logic_sounds::take_cue(&self.voices.logic_sounds, &def, outcome)
                .map(str::to_owned);
        if let Some(variant) = variant {
            self.audio
                .sound
                .play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
        }
    }
}
