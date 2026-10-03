//! Листовые акты: `LeafAct` и неразрешённая ссылка `UnresolvedRefAct`.

use super::*;

/// One verb of the language: a stub that logs its call, plus the real timing of the three verbs
/// whose duration the campaign's pacing depends on.
#[derive(Debug)]
pub struct LeafAct {
    pub(super) verb: ActVerbKind,
    pub(super) text: String,
    /// Kept verbatim so the event this act logs can carry them; see [`ActEvent::args`].
    pub(super) args: Vec<Arg>,
    pub(super) timing: Timing,
    pub(super) game_ending: bool,
    pub(super) started: bool,
    pub(super) done: bool,
    pub(super) logged: bool,
    /// Task C3: the per-act fields the two multi-takt campaign verbs keep — `WinGameAct+12` and
    /// `MovieAct+34`. See [`super::act_campaign`].
    pub(super) campaign: CampaignState,
}

impl LeafAct {
    /// Build the act for one parsed verb call.
    #[must_use]
    pub fn new(call: &ActVerb) -> Self {
        let timing = match call.kind {
            // ⚠️ `wait` is the one verb whose number may be written as a float (`wait(0.5)` is
            // legal grammar, unused in shipped data), and the original stores it as `f32`. Keeping
            // it as `f64` here would drift against the original by whatever the `f32` rounding
            // costs, and only in scenes long enough to notice.
            ActVerbKind::Wait => Timing::Wait {
                #[allow(clippy::cast_possible_truncation)]
                remaining: call.args.first().and_then(Arg::as_number).unwrap_or(0.0) as f32,
            },
            ActVerbKind::CamFocus => Timing::CamFocus { started_at: 0.0 },
            // `PoL::CamFollowAct`'s constructor leaves `+24` (the entity) null; so does this.
            ActVerbKind::CamFollow => Timing::CamFollow { attached: false },
            // C2: `PoL::DoorAct`'s constructor `sub_62FF20` leaves `+24` (the remainder) at 0 and
            // `start` fills it in — so does this.
            ActVerbKind::Open | ActVerbKind::Close => Timing::Door { remaining: 0.0 },
            // D1: `PoL::MovePersonAct`'s constructor leaves `+64` (the activity) null and `start`
            // fills it in -- so does this.
            verb if crate::logic::pol::act_move::is_move_verb(verb) => {
                Timing::Move { started: None }
            }
            // E1: `PoL::SayAct`'s constructor stores only the two strings; the window it opens
            // does not exist until `update` runs -- so does this.
            ActVerbKind::Say => Timing::Say {
                state: crate::logic::pol::act_say::SayState::NotShown,
            },
            // Конструктор `630D40` ничего не создаёт — вся работа в
            // `start`/`update`, как у MovePersonAct.
            ActVerbKind::Shoot | ActVerbKind::Kill | ActVerbKind::Die => Timing::ShootDie {
                state: crate::logic::pol::act_shoot::ShootDieState::AwaitingShot,
            },
            // V1b. ТОЛЬКО без `force_`: `force_add_hero` берёт молча, это и есть смысл приставки.
            ActVerbKind::AddHero => Timing::Recruit {
                state: crate::logic::pol::act_entity::RecruitState::NotAsked,
            },
            _ => Timing::Instant,
        };
        Self {
            verb: call.kind,
            text: call_text(call.kind, &call.args),
            args: call.args.clone(),
            timing,
            game_ending: matches!(call.kind, ActVerbKind::WinGame | ActVerbKind::LooseGame),
            started: false,
            done: false,
            logged: false,
            campaign: CampaignState::default(),
        }
    }

    /// The call as the log will spell it.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

impl Act for LeafAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.started = true;
        match &mut self.timing {
            // D2: `CameraFocusAct::start` 0x633E20 resolves the target, stamps the clock and asks
            // the camera to fly -- OR, when all three lookups miss, stamps the clock half a second
            // in the PAST so the act is over on its first `update` (`0x633F02`). See
            // [`super::act_cam::focus_start`].
            Timing::CamFocus { started_at } => {
                let found = crate::logic::pol::act_cam::focus_start(&self.args, ctx);
                *started_at = if found {
                    ctx.time
                } else {
                    ctx.time - CAMFOCUS_SECONDS
                };
            }
            // D2: `CamFollowAct::start` 0x631E70 finds the body ONCE and remembers whether it
            // was there; the aiming itself happens in every `update` below.
            Timing::CamFollow { attached } => {
                *attached = crate::logic::pol::act_cam::follow_start(&self.args, ctx);
            }
            // C2: `PoL::DoorAct::start` 0x62FFA0 moves the door and takes its duration back.
            Timing::Door { .. } => {
                let seconds = crate::logic::pol::act_entity::door_start(self.verb, &self.args, ctx);
                self.timing = Timing::Door { remaining: seconds };
            }
            // D1: `PoL::MovePersonAct::start` 0x633810 finds the body, resolves the target,
            // builds the path and creates the move activity -- or gives up, silently.
            Timing::Move { .. } => {
                let started = crate::logic::pol::act_move::move_start(self.verb, &self.args, ctx);
                self.timing = Timing::Move { started };
            }
            // E1: `PoL::SayAct` overrides no `start` at all -- slot 5 is the base's, and every
            // thing it does lives in slot 6. So does this.
            Timing::Instant | Timing::Wait { .. } | Timing::Say { .. } | Timing::Recruit { .. } => {
            }
            // `630F10`: создать выстрел (или сразу перейти к смерти у die).
            Timing::ShootDie { .. } => {
                let state_now = crate::logic::pol::act_shoot::start(self.verb, &self.args, ctx);
                self.timing = Timing::ShootDie { state: state_now };
            }
        }
    }

    fn update(&mut self, ctx: &mut ActCtx<'_>, dt: f32) {
        if !self.logged {
            self.logged = true;
            ctx.record_call(self.verb, self.text.clone(), self.args.clone());
            // C1 and C2: the instant verbs that touch the level do it HERE, in the frame the
            // original's instant acts run their body and set `done = 1`. `open`/`close` are absent
            // by design — their work happened in `start` above.
            crate::logic::pol::act_world::perform(self.verb, &self.args, ctx);
            crate::logic::pol::act_entity::perform(self.verb, &self.args, ctx);
        }
        // Task C3. `ready` is false only while a multi-takt campaign verb is still running
        // (`wingame`'s first takt, `movie(X, level)`'s first takt); every other verb answers true
        // and this line changes nothing about the timings above.
        let ready = act_campaign::perform(self.verb, &self.args, &mut self.campaign, ctx);
        match &mut self.timing {
            Timing::Instant => self.done = ready,
            Timing::Wait { remaining } => {
                // `[ДИЗ]` 0x62FEF0: `subss` then `comiss xmm0(0.0), remaining; jb skip`, i.e. keep
                // waiting while `0.0 < remaining`. Spelled `<= 0.0` the NaN case matches too.
                *remaining -= dt;
                if *remaining <= 0.0 {
                    self.done = true;
                }
            }
            Timing::CamFocus { started_at } => {
                if ctx.time - *started_at >= CAMFOCUS_SECONDS {
                    self.done = true;
                }
            }
            // D2: `CamFollowAct::update` 0x631EA0 re-aims EVERY frame and never sets `done` --
            // the slot has no completion test in it at all.
            Timing::CamFollow { attached } => {
                crate::logic::pol::act_cam::follow_update(&self.args, *attached, ctx);
            }
            // C2: `PoL::DoorAct::update` 0x630040 is `wait`'s countdown over the remainder `start`
            // took off the door.
            Timing::Door { remaining } => {
                *remaining -= dt;
                if *remaining <= 0.0 {
                    self.done = true;
                }
            }
            // D1: `PoL::MovePersonAct::update` 0x633AB0 -- ask the activity whether it is still
            // running, and on the frame it is not, put the saved movement parameters back and
            // finish. `dt` takes no part: a walk is measured by the walk, not by the clock.
            Timing::Move { started } => {
                let started = *started;
                self.done = crate::logic::pol::act_move::move_update(started, ctx);
            }
            // E1: показать окно и держать очередь, пока игрок его не закроет. Единственный
            // `match`-рукав, который может НЕ завершиться в первом же `update` и при этом не
            // тратить `dt`: время показа копится в планировщике для следующего акта.
            Timing::Say { state } => {
                let mut state_now = *state;
                self.done = crate::logic::pol::act_say::update(&self.args, &mut state_now, ctx);
                self.timing = Timing::Say { state: state_now };
            }
            // V1b: тот же приём, что у реплики — спросить, держать очередь, вступить по ответу.
            Timing::Recruit { state } => {
                let mut state_now = *state;
                self.done =
                    crate::logic::pol::act_entity::recruit_update(&self.args, &mut state_now, ctx);
                self.timing = Timing::Recruit { state: state_now };
            }
            // `631170`: ждать активность; по завершении — смерть в kill-режиме.
            Timing::ShootDie { state } => {
                let mut state_now = *state;
                self.done = crate::logic::pol::act_shoot::update(
                    self.verb,
                    &self.args,
                    &mut state_now,
                    ctx,
                );
                self.timing = Timing::ShootDie { state: state_now };
            }
        }
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.done
    }

    fn is_terminating(&self) -> bool {
        !matches!(self.timing, Timing::CamFollow { .. })
    }

    fn is_game_ending(&self) -> bool {
        self.game_ending
    }

    fn stop(&mut self, _ctx: &mut ActCtx<'_>) {
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "leaf"
    }
}

/// A reference to an act nobody declared. The original resolves names in a pass of its own and
/// leaves nothing behind when the pass finds nothing; the port keeps an act, so the miss shows up
/// in the log instead of vanishing.
#[derive(Debug)]
pub struct UnresolvedRefAct {
    pub(super) name: String,
    pub(super) started: bool,
    pub(super) done: bool,
}

impl UnresolvedRefAct {
    /// The name that did not resolve.
    #[must_use]
    pub fn missing(&self) -> &str {
        &self.name
    }
}

impl Act for UnresolvedRefAct {
    fn start(&mut self, _ctx: &mut ActCtx<'_>) {
        self.started = true;
    }

    fn update(&mut self, _ctx: &mut ActCtx<'_>, _dt: f32) {
        self.done = true;
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn is_done(&self) -> bool {
        self.done
    }

    fn stop(&mut self, _ctx: &mut ActCtx<'_>) {
        self.started = false;
    }

    fn name(&self) -> &'static str {
        "unresolved-ref"
    }
}
