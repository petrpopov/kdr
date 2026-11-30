//! Отряд по скрипту: предложение вернуться в команду и уход из отряда.

use super::*;

impl GameScene {
    /// ≙ `sub_5C6BF0` — предложение вступить, которое `sub_5D04B0` делает ПОСЛЕ сигнала `on_talk`: кто числится в ростере (счётчик `add_hero` положителен), но не в команде 4, при месте в отряде и достаточном звании получает «Взять %s в команду?»; у бойца, которого нельзя уволить (`+108 == 0`), вступление без вопроса. Именно так возвращается уволенный кнопкой: `sub_589E10` ростера не трогает, а скриптовый `remove_hero` его гасит (Мору после сюжета не предлагается). `true` — предложение сделано, болтовня молчит (`sub_5D04B0`: `sub_5C6BF0 == 0 && …`). Ответ забирает [`Self::settle_rejoin_offer`].
    pub(in crate::level::scene) fn rejoin_offer(&mut self, sys_id: &str) -> bool {
        use crate::logic::pol::world::ScriptWorld as _;
        if !squad::roster::peek(|roster| roster.allows(sys_id)) || self.questions.recruit.is_some()
        {
            return false;
        }
        let Some(index) = self.body_by_sys_name(sys_id) else {
            return false;
        };
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        if placement.section != Section::People || placement.team == squad::PLAYER_TEAM {
            return false;
        }
        let (rank, cannot_dismiss) = (placement.rank, placement.cannot_dismiss);
        if let Some(refusal) = self.join_refusal(sys_id, rank, cannot_dismiss) {
            let shown = self.shown_body_name(index);
            let line = str_res::format1(self.level.strings.get(refusal), &shown);
            self.post_message(line);
            return false;
        }
        if cannot_dismiss || self.recruit_ask(sys_id) != RecruitAsk::Asked {
            if self.squad_add(sys_id) {
                self.mirror_hero(sys_id, true);
            }
            return true;
        }
        if let Some(pending) = self.questions.recruit.as_mut() {
            pending.offer = true;
        }
        true
    }

    /// Забрать ответ на предложение [`Self::rejoin_offer`] (у него нет акта-получателя): «да» — вступление, «нет» — предложение повторится на следующем разговоре.
    pub(in crate::level::scene) fn settle_rejoin_offer(&mut self) {
        let answered = self
            .questions
            .recruit
            .as_ref()
            .is_some_and(|pending| pending.offer && pending.answer.is_some());
        if !answered {
            return;
        }
        let Some(pending) = self.questions.recruit.take() else {
            return;
        };
        if pending.answer == Some(true) {
            use crate::logic::pol::world::ScriptWorld as _;
            if self.squad_add(&pending.sys_id) {
                self.mirror_hero(&pending.sys_id, true);
            }
        }
    }

    /// Состав отряда сменился мимо глагола скрипта — отразить в `hero(X)` кампании
    /// ([`crate::logic::pol::runtime::PolRuntime::hero_membership`]). ⛔ Только вне кадра кампании:
    /// `with` не реентерабелен, а скриптовые `add_hero`/`remove_hero` пишут `hero(X)` сами.
    pub(in crate::level::scene) fn mirror_hero(&mut self, sys_id: &str, in_squad: bool) {
        let assets = std::rc::Rc::clone(&self.level.assets);
        crate::logic::pol::runtime::with(&assets, |campaign| {
            campaign.hero_membership(sys_id, in_squad);
        });
    }

    /// Сущностная половина ухода из отряда `4 → 8` (`sub_5287F0(тело, 8)`). `voices` — реплики
    /// `0x2C`/`0x2D`: их шлёт только кнопка «выгнать» (`{ДИЗ 0x589FA2: push 0x2c}`, `{ДИЗ
    /// 0x589FE9: push 0x2d}` в `sub_589E10`); `sub_5287F0` целиком (`0x5287F0..0x528D50`) шлёт лишь
    /// `0x2E`/`0x2F` и только ВХОДЯЩЕМУ, поэтому скриптовый `remove_hero` (`sub_5C71A0`) молчит.
    pub(in crate::level::scene) fn squad_leave(&mut self, sys_id: &str, voices: bool) -> bool {
        let Some(index) = self.body_by_sys_name(sys_id) else {
            return false;
        };
        let Some(placement) = self.try_body_mut(index) else {
            return false;
        };
        if placement.team != squad::PLAYER_TEAM {
            return false;
        }
        placement.team = String::new();
        placement.subteam = String::new();
        // И слово записи, `[ДИЗ 0x5C71BF: mov [ebp+0xc], 8]` → `sub_5287F0(тело, 8)`.
        self.world.entities.set_team(index, registry::TEAM_CIVILIAN);
        if let Some((_, gathered)) = &mut self.world.exit_gathering {
            gathered.remove(&index);
        }
        self.world
            .squad
            .members
            .retain(|member| member.person != sys_id);
        if self.world.selected == Some(index) {
            self.world.selected = None;
        }
        // Реплики об уходе — зеркало пополнения и тоже ПОСЛЕ смены команды: уходящий из команды 4 уже вышел, обход `broadcast_teammate_voices` его не найдёт, а `dismiss` он получает первым аргументом (`recon-recruit-phrases.md` §4, п. 3).
        if voices {
            self.broadcast_teammate_voices(
                index,
                EntityEvent::TEAMMATE_DISMISS,
                EntityEvent::TEAMMATE_LEAVE,
            );
        }
        // Зеркало `aiu_join` — {ДАН} `aiu_leave` «`%s` покинул(а) команду».
        let shown = self
            .try_body(index)
            .map(|placement| placement.display_name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| sys_id.to_owned());
        let line = str_res::format1(self.level.strings.get("aiu_leave"), &shown);
        self.post_message(line);
        eprintln!(
            "kdrport level {}: remove_hero({sys_id}) -- left, squad is now {}",
            self.level.name,
            self.world.squad.len()
        );
        true
    }
}
