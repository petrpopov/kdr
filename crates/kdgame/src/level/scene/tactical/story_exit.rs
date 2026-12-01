//! YOLO «финал миссии по разговору»: сверка ожидающего финала с живым миром.
//!
//! Решение принимает [`crate::logic::pol::story_exit::decide`]; здесь только сбор фактов сцены:
//! собеседник (жив и стоит на карте) и достижимость штатного подхода хотя бы одним управляемым
//! бойцом. Ничего не сериализуется: ожидание живёт в
//! [`crate::logic::pol::registry::Registry`] и восстановится после загрузки этим же проходом.

use crate::level::scene::*;

impl GameScene {
    /// Один проход сверки ожидающих проверенных финалов. Зовётся в начале [`Self::pump_campaign`],
    /// ВНЕ заёма кампании (`runtime::with`): иначе второй `with` для запуска акта упрётся в тот же
    /// `RefCell`.
    ///
    /// * ожидание без изменений — остаётся;
    /// * опция выключена, собеседник исчез/погиб или подход недостижим — исходный финал
    ///   запускается один раз;
    /// * условие стало ложным, уже начался выход или проигрыш — ожидание снимается без запуска;
    /// * играет другая сцена (катсцена/ролик) — ждём, не ставим финал параллельно.
    pub(in crate::level::scene) fn reconcile_story_exits(&mut self) {
        use crate::logic::pol::story_exit::{self, HoldAction, NpcState};

        let assets = std::rc::Rc::clone(&self.level.assets);
        let (waits, queued) = crate::logic::pol::runtime::with(&assets, |campaign| {
            (campaign.story_exit_waits(), campaign.script_holds_the_game())
        });
        if waits.is_empty() {
            return;
        }
        let option_on = story_exit::enabled();
        let defeat_or_exit = self.story_exit_defeat_or_exit();
        // В очереди уже может стоять исходный проигрыш. Сначала даём ему выполниться.
        let scene_busy = queued || self.story_exit_scene_busy();
        for wait in waits {
            // Достижимость проверяем по расписанию. Выключение опции и выход не ждут сверки.
            if option_on && !wait.check && !defeat_or_exit {
                continue;
            }
            let (npc, reachable) = if option_on && !scene_busy && !defeat_or_exit {
                let npc = self.story_exit_npc_state(wait.speaker);
                let reachable = npc == NpcState::Available && self.story_exit_reachable(wait.speaker);
                (npc, reachable)
            } else {
                (NpcState::Missing, false)
            };
            match story_exit::decide(option_on, true, defeat_or_exit, scene_busy, npc, reachable) {
                HoldAction::Keep => {
                    if !scene_busy && !wait.notified {
                        let name = self
                            .body_by_sys_name(wait.speaker)
                            .map(|index| self.shown_body_name(index))
                            .unwrap_or_else(|| wait.speaker.to_owned());
                        self.post_message(format!(
                            "Финал миссии: поговорите с {name} — сцена начнётся после разговора."
                        ));
                        crate::logic::pol::runtime::with(&assets, |campaign| {
                            campaign.mark_story_exit_notified(wait.trigger);
                        });
                    }
                }
                HoldAction::Fire => {
                    let reason = if option_on {
                        "talk is not possible"
                    } else {
                        "manual story exit is disabled"
                    };
                    eprintln!(
                        "kdrport level {}: story exit {} -- {reason}, the original final runs",
                        self.level.name, wait.speaker
                    );
                    crate::logic::pol::runtime::with(&assets, |campaign| {
                        campaign.story_exit_resolve(wait.trigger, true);
                    });
                }
                HoldAction::Drop => {
                    crate::logic::pol::runtime::with(&assets, |campaign| {
                        campaign.story_exit_resolve(wait.trigger, false);
                    });
                }
            }
        }
    }

    /// Идёт выход с карты или проигрыш: параллельный финал не ставится (и не обрывает уже начатое).
    fn story_exit_defeat_or_exit(&self) -> bool {
        self.shell.game_ended.is_some()
            || self.shell.pending_menu.is_some()
            || self.shell.pending_level_change.is_some()
            || self.shell.transit_departure.is_some()
    }

    /// Играет сюжетная сцена или ролик: финал подождёт, а не встанет поверх.
    fn story_exit_scene_busy(&self) -> bool {
        self.ui.scene_mode.is_active()
            || self.shell.movie.is_some()
            || self.shell.loading_hold.is_some()
    }

    /// Живой собеседник на карте. Сырая колонка `team` НЕ решает: у этих сцен она `enemy` и у
    /// мэра, и у Сильвио; враждебность тоже не отсекается — `Use`-курсор по Alt стоит в цепочке
    /// `sub_573360` раньше осмотра сущности и даёт разговор с любым живым телом.
    fn story_exit_npc_state(&self, speaker: &str) -> crate::logic::pol::story_exit::NpcState {
        use crate::logic::pol::story_exit::NpcState;
        if self.body_by_sys_name(speaker).is_some() {
            NpcState::Available
        } else if self.bodies().any(|(_, body)| body.sys_name == speaker) {
            NpcState::Gone
        } else {
            NpcState::Missing
        }
    }

    /// Достижим ли штатный подход к собеседнику хотя бы одним управляемым бойцом: та же волна и
    /// тот же выбор клетки, что у [`Self::start_use_approach`], а не расстояние по прямой.
    fn story_exit_reachable(&self, speaker: &str) -> bool {
        let Some(target) = self.body_by_sys_name(speaker) else {
            return false;
        };
        let Some(target_hex) = self.try_body(target).map(|body| body.hex) else {
            return false;
        };
        let actors: Vec<usize> = self
            .world
            .entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::PLACE_ON_MAP,
            )
            .map(|(number, _)| number)
            .collect();
        actors.into_iter().any(|actor| {
            if actor == target || self.is_gone(actor) {
                return false;
            }
            let Some(actor_hex) = self.try_body(actor).map(|body| body.hex) else {
                return false;
            };
            self.use_approach_goal(actor_hex, target, target_hex)
                .is_some()
        })
    }
}
