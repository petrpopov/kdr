//! Листовые акты: `LeafAct` и неразрешённая ссылка `UnresolvedRefAct`.

use super::*;

/// Один глагол языка: заглушка с журналом вызова плюс настоящий тайминг трёх глаголов, от которых
/// зависит темп кампании.
#[derive(Debug)]
pub struct LeafAct {
    pub(super) verb: ActVerbKind,
    pub(super) text: String,
    pub(super) args: Vec<Arg>,
    pub(super) timing: Timing,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(super) game_ending: bool,
    pub(super) started: bool,
    pub(super) done: bool,
    pub(super) logged: bool,
    /// Поля двух многотактных глаголов кампании: `WinGameAct+12` и `MovieAct+34` (см.
    /// [`super::act_campaign`]).
    pub(super) campaign: CampaignState,
}

impl LeafAct {
    #[must_use]
    pub fn new(call: &ActVerb) -> Self {
        let timing = match call.kind {
            // `wait` — единственный глагол с дробным числом (`wait(0.5)` законно, в данных не
            // встречается); оригинал хранит `f32`, `f64` дал бы расхождение.
            ActVerbKind::Wait => Timing::Wait {
                #[allow(clippy::cast_possible_truncation)]
                remaining: call.args.first().and_then(Arg::as_number).unwrap_or(0.0) as f32,
            },
            ActVerbKind::CamFocus => Timing::CamFocus { started_at: 0.0 },
            // `cam` и `camspline` — один узел 42 (`CAMSPLINE_ACT`), один класс.
            ActVerbKind::CamSpline | ActVerbKind::Cam => Timing::CamSpline {
                ends_at: 0.0,
                all_floors_before: false,
            },
            // Конструктор `PoL::CamFollowAct` оставляет `+24` (сущность) пустым — и здесь так же.
            ActVerbKind::CamFollow => Timing::CamFollow { attached: false },
            // Конструктор `PoL::DoorAct` `sub_62FF20` оставляет `+24` (остаток) нулём, его заполняет `start`.
            ActVerbKind::Open | ActVerbKind::Close => Timing::Door { remaining: 0.0 },
            ActVerbKind::KdrSurround => Timing::Group {
                moves: [None; crate::logic::pol::act_port::SURROUND_BODIES],
            },
            // Конструктор `PoL::MovePersonAct` оставляет `+64` (активность) пустым, `start` заполняет.
            verb if crate::logic::pol::act_move::is_move_verb(verb) => {
                Timing::Move { started: None }
            }
            // Конструктор `PoL::SayAct` хранит только две строки; окно появляется в `update`.
            ActVerbKind::Say => Timing::Say {
                state: crate::logic::pol::act_say::SayState::NotShown,
            },
            // Конструктор `630D40` ничего не создаёт — вся работа в `start`/`update`.
            ActVerbKind::Shoot | ActVerbKind::Kill | ActVerbKind::Die => Timing::ShootDie {
                state: crate::logic::pol::act_shoot::ShootDieState::AwaitingShot,
            },
            // ТОЛЬКО без `force_`: `force_add_hero` берёт молча — в этом смысл приставки.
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

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn text(&self) -> &str {
        &self.text
    }
}

impl Act for LeafAct {
    fn start(&mut self, ctx: &mut ActCtx<'_>) {
        self.started = true;
        match &mut self.timing {
            // `CameraFocusAct::start` 0x633E20: находит цель, ставит часы, просит камеру лететь;
            // если все три поиска промахнулись — ставит часы на полсекунды в ПРОШЛОЕ, и акт
            // кончается на первом `update` (`0x633F02`), [`super::act_cam::focus_start`].
            // YOLO «Квесты без разговоров»: в молчащем разговоре камера не едет и не ждёт.
            Timing::CamFocus { started_at } if ctx.quiet_talk() => {
                *started_at = ctx.time - CAMFOCUS_SECONDS;
            }
            Timing::CamFocus { started_at } => {
                let found = crate::logic::pol::act_cam::focus_start(&self.args, ctx);
                *started_at = if found {
                    ctx.time
                } else {
                    ctx.time - CAMFOCUS_SECONDS
                };
            }
            // `CamSplineAct::start` 0x631F90: пролёт уровня оператору, конец = сейчас + длина.
            Timing::CamSpline {
                ends_at,
                all_floors_before,
            } => {
                *all_floors_before = ctx.world().all_floors_shown();
                if let Some(seconds) = crate::logic::pol::act_cam::spline_start(&self.args, ctx) {
                    *ends_at = ctx.time + seconds;
                }
                // Хвост `start` безусловный, и при пустом пролёте тоже: `{ДИЗ}` слот 76 уровня
                // (`sub_420A40`, `mov byte ptr [0x70c048], al`) с `1` — на время пролёта видны все
                // этажи, крыши тоже.
                ctx.world().show_all_floors(true);
            }
            // `CamFollowAct::start` 0x631E70 ищет тело ОДИН раз и помнит, нашёл ли; наведение — в
            // каждом `update`.
            Timing::CamFollow { attached } => {
                *attached = crate::logic::pol::act_cam::follow_start(&self.args, ctx);
            }
            // `PoL::DoorAct::start` 0x62FFA0: двигает дверь и забирает её длительность.
            Timing::Door { .. } => {
                let seconds = crate::logic::pol::act_entity::door_start(self.verb, &self.args, ctx);
                self.timing = Timing::Door { remaining: seconds };
            }
            // `PoL::MovePersonAct::start` 0x633810: находит тело, разрешает цель, строит путь,
            // создаёт активность — или молча сдаётся.
            Timing::Move { .. } => {
                let started = crate::logic::pol::act_move::move_start(self.verb, &self.args, ctx);
                self.timing = Timing::Move { started };
            }
            Timing::Group { moves } => {
                *moves = crate::logic::pol::act_port::surround_start(&self.args, ctx);
            }
            // `PoL::SayAct` не переопределяет `start` (слот 5 базовый), вся работа в слоте 6.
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
            // Мгновенные глаголы, трогающие уровень, делают это ЗДЕСЬ, в кадр, где оригинал
            // выполняет тело и ставит `done = 1`;
            // `open`/`close` отсутствуют — их работа в `start`.
            crate::logic::pol::act_world::perform(self.verb, &self.args, ctx);
            crate::logic::pol::act_entity::perform(self.verb, &self.args, ctx);
            crate::logic::pol::act_port::perform(self.verb, &self.args, ctx);
        }
        // `ready` ложно только пока многотактный глагол кампании (первый такт `wingame`/`movie(X,
        // level)`) ещё идёт.
        let ready = act_campaign::perform(self.verb, &self.args, &mut self.campaign, ctx);
        match &mut self.timing {
            Timing::Instant => self.done = ready,
            // YOLO «Квесты без разговоров»: пауза перед репликой, которой не будет, не нужна.
            Timing::Wait { .. } if ctx.quiet_talk() => self.done = true,
            Timing::Wait { remaining } => {
                // `{ДИЗ}` 0x62FEF0: `subss`, затем `comiss xmm0(0.0), remaining; jb skip` — ждём,
                // пока `0.0 < remaining`; `<= 0.0` ловит и NaN.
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
            // `CamSplineAct::update` 0x632150: `now − end >= 0` → готов.
            Timing::CamSpline {
                ends_at,
                all_floors_before,
            } => {
                if ctx.time - *ends_at >= 0.0 {
                    self.done = true;
                    // `sub_632150`: тот же слот 76 со значением `+32`, снятым в `start`.
                    let before = *all_floors_before;
                    ctx.world().show_all_floors(before);
                }
            }
            // `CamFollowAct::update` 0x631EA0 наводит КАЖДЫЙ кадр и `done` не ставит — проверки
            // завершения в слоте нет.
            Timing::CamFollow { attached } => {
                crate::logic::pol::act_cam::follow_update(&self.args, *attached, ctx);
            }
            // `PoL::DoorAct::update` 0x630040 — обратный отсчёт `wait` по остатку, взятому `start`.
            Timing::Door { remaining } => {
                *remaining -= dt;
                if *remaining <= 0.0 {
                    self.done = true;
                }
            }
            // `PoL::MovePersonAct::update` 0x633AB0: спросить активность, кончилась ли; в кадр
            // окончания вернуть сохранённые параметры
            // движения и завершиться. `dt` не участвует: ходьбу меряет ходьба.
            Timing::Move { started } => {
                let started = *started;
                self.done = crate::logic::pol::act_move::move_update(started, ctx);
            }
            Timing::Group { moves } => {
                self.done = crate::logic::pol::act_port::surround_update(moves, ctx);
            }
            // Показать окно и держать очередь, пока игрок не закроет. Единственная ветвь, что может
            // не завершиться в первом `update`
            // и не тратить `dt`: время показа копится в планировщике для следующего акта.
            Timing::Say { state } => {
                let mut state_now = *state;
                self.done = crate::logic::pol::act_say::update(&self.args, &mut state_now, ctx);
                self.timing = Timing::Say { state: state_now };
            }
            // Тот же приём, что у реплики: спросить, держать очередь, вступить по ответу.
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

/// Ссылка на необъявленный акт.
/// Оригинал разрешает имена отдельным проходом и при промахе ничего не оставляет;
/// порт хранит акт, чтобы промах попал в журнал.
#[derive(Debug)]
pub struct UnresolvedRefAct {
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(super) name: String,
    pub(super) started: bool,
    pub(super) done: bool,
}

impl UnresolvedRefAct {
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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
