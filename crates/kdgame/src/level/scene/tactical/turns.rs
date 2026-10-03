//! Тактика: кольцо ходов, ход стороны, повороты, обход.

use crate::level::scene::*;

/// A body turning ON THE SPOT -- the port's `RotateActivity` (vtable `0x697F50`, tick
/// `sub_5BCBC0`).
///
/// `thinkAttack` queues one of these INSTEAD of a shot whenever the body is not yet turned onto its
/// target ([`crate::logic::activity::is_turned_onto`], threshold `AIM_EPSILON` = 6 degrees), and
/// `thinkLookRound` queues one per leg of its three-step sweep. Before M8.3 the port had no such
/// activity at all: an AI body shot in whatever direction it happened to be facing, and never
/// turned unless it was walking.
///
/// It is separate from [`ActiveMovement`] rather than a zero-hex walk because
/// [`crate::logic::movement::MovingBody::start`] refuses an empty route by construction -- and
/// because in the original they ARE two different classes.
pub(in crate::level::scene) struct ActiveRotation {
    /// Index into [`GameScene::bodies`].
    pub(in crate::level::scene) index: usize,
    /// Where the body is turning to, in the stored facing convention
    /// ([`crate::logic::facing`]'s module doc).
    pub(in crate::level::scene) target_facing: f32,
    /// As [`ActiveMovement::camera_follows`] -- `sub_52AB50`'s answer for this activity.
    pub(in crate::level::scene) camera_follows: bool,
    /// `sub_5BC980`'s `+0x2C`: the movement points this turn has left to pay, snapshotted from
    /// [`crate::logic::movepoints::turn_cost`] (`sub_527830`) when the activity is built and
    /// drained by [`Self::bill`] as the body swings round.
    ///
    /// A RESERVE, not a running total: the original bills the body one point per threshold crossing
    /// and flushes whatever is left of this the moment the turn lands, so the sum a turn costs is
    /// always exactly the snapshot.
    pub(in crate::level::scene) mp_reserve: i32,
    /// `sub_5BC980`'s `+0x1C`: the heading the last movement point was billed at.
    ///
    /// The original leaves this `0` in the constructor and writes the body's live heading into it on
    /// the activity's FIRST tick; this port writes the same value one step earlier, at construction,
    /// because nothing can turn the body in between. Either way the first tick's delta is zero.
    pub(in crate::level::scene) billing_mark: f32,
    /// `sub_5BC980`'s `+0x24`: how far the body must swing past [`Self::billing_mark`] to owe
    /// another point. The original snapshots `dword_703F64` here; this port snapshots
    /// [`crate::logic::unit_inv::UnitInv::turn_threshold_radians`], which is the value the shipped
    /// `unit_inv.txt` overwrites that global with.
    ///
    /// `0.0` when the level has no `unit_inv.txt` at all -- there is no threshold to cross then, and
    /// [`Self::mp_reserve`] is `0` for the same reason.
    pub(in crate::level::scene) billing_threshold: f32,
    /// `sub_5BC980`'s `+0x30`, INVERTED: the original stores `((flags & 1) == 0)`, "billing is
    /// off", and this stores "billing is on" so the field reads the way the code that tests it does.
    ///
    /// Bit `0` of the mask `thinkAttack`/`thinkLookRound` pass is what builds the `UpdateMPDrv` link
    /// that actually takes the point, and it also gates the end-of-turn flush. Both of this port's
    /// masks ([`crate::logic::activity::MASK_ROTATE_AIM`],
    /// [`crate::logic::activity::MASK_ROTATE_SWEEP`]) carry it, so both the aim turn and every leg
    /// of a look-round are billed; the field exists rather than being assumed because the bit is a
    /// per-call argument in the original, not a property of the class.
    pub(in crate::level::scene) billing_enabled: bool,
}

impl ActiveRotation {
    /// `sub_5BCBC0` steps 5 and 7: how many movement points this tick takes off the body.
    ///
    /// Two separate deductions, and it took the audit two sessions to see that they add up:
    ///
    /// * **step 5** -- `|cur - +0x1C| > +0x24 && +0x2C > 0` bills exactly ONE point and re-marks,
    ///   which is what makes a player watch the points drain while the body swings;
    /// * **step 7** -- on the tick the turn lands, `sub_5BCB50(unit, -(+0x2C))` bills whatever is
    ///   LEFT of the reserve. The minus sign fooled the previous session into reading this as a
    ///   refund; `sub_5BCB50` ADDS its argument, so a negative one is a charge
    ///
    /// Hence the invariant this port's tests pin: a completed turn costs exactly
    /// [`Self::mp_reserve`]'s initial value, i.e. exactly
    /// [`crate::logic::movepoints::turn_cost`], no matter how coarse or fine the ticks were. A tick
    /// so long that it swings past several thresholds at once does NOT get the excess free -- it is
    /// collected by step 7.
    ///
    /// The comparison is the original's plain `fabs`, with no shortest-arc fold (`sub_527830` folds,
    /// this does not). A turn crossing the `0`/`2pi` seam therefore reads one huge delta and bills a
    /// point early; the TOTAL is unaffected, because the reserve caps step 5 and step 7 makes up any
    /// shortfall. Folding here would be an invention, so it is not done.
    pub(in crate::level::scene) fn bill(&mut self, heading: f32, reached: bool) -> i32 {
        if !self.billing_enabled || self.billing_threshold <= 0.0 {
            return 0;
        }
        let mut spent = 0;
        if self.mp_reserve > 0 && (heading - self.billing_mark).abs() > self.billing_threshold {
            self.mp_reserve -= 1;
            self.billing_mark = heading;
            spent += 1;
        }
        if reached {
            spent += self.mp_reserve;
            self.mp_reserve = 0;
        }
        spent
    }
}

impl GameScene {
    /// **`R7`: `sub_50DBC0` — очки хода ВСЕМ записям, вторым шагом загрузки уровня.**
    ///
    /// `[ДИЗ 0x50DBC9..0x50DC0C]`:
    ///
    /// ```text
    /// 0x50dbc9  push 0x3b0000 / push 0xff / push 0x700   ; все виды, все стороны, где угодно
    /// 0x50dc05  push dword ptr [edx]                     ; ОДИН аргумент -- сама запись
    /// 0x50dc07  call 0x527570
    /// 0x50dc0c  add esp, 4                               ; ⇒ cdecl, ровно один аргумент
    /// ```
    ///
    /// ⚠️ **Псевдокод печатает у `sub_527570` два аргумента** (`sub_527570(*v3, v1[0])`) — их
    /// один, и `add esp, 4` это доказывает. Внутри на стеке собирается
    /// `AIUtilsDetail::EntityTurnCalcer` и зовётся слот `4` записи; для человека это то же
    /// присваивание `sub_51FCC0`, что и на начале хода ([`turn::mp_restore`]).
    ///
    /// Отсюда и берётся «у всех существ полные очки хода ДО первого хода»: без этого шага очки
    /// получала бы только сторона, чей ход начинается первым.
    ///
    /// ⚠️ **На шипнутых данных этот шаг ничего не меняет, и это замер, а не догадка.** Раздача
    /// уже произошла при расстановке: `[ДИЗ 0x54CFC8..0x54CFD7]` внутри `sub_54C000` —
    /// `call 0x5165F0` (полный запас хода из характеристик), сразу за ним `call 0x51FCC0`
    /// (присваивание в живой баланс). Порт делает то же самое (`current_mp` берётся из
    /// `movement.turn_start_mp` при расстановке), поэтому проверка
    /// `loading_a_level_hands_a_full_turns_worth_to_every_body_not_just_the_first_side` зелена и
    /// БЕЗ этого вызова — проверено мутацией. Узел перенесён потому, что он есть у оригинала, а
    /// его ненаблюдаемость названа вслух, а не спрятана: как только между расстановкой и концом
    /// загрузки появится что-то тратящее очки (скриптовый акт первой сцены), разница станет
    /// видимой, и проверка её поймает.
    pub(in crate::level::scene) fn refill_every_bodys_move_points(&mut self) {
        let bodies: Vec<(usize, Option<i32>)> = self
            .entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, entry)| {
                (
                    number,
                    entry
                        .payload()
                        .placement()
                        .movement
                        .as_ref()
                        .map(|movement| movement.turn_start_mp),
                )
            })
            .collect();
        for (number, mp) in turn::mp_restore(bodies) {
            if let Some(placement) = self.try_body_mut(number) {
                placement.current_mp = Some(mp);
            }
        }
    }

    pub(in crate::level::scene) fn pump_turn_ring(&mut self) {
        // (`-autoturn`): hand the player's turn straight back, exactly as pressing `N` would.
        //
        // Asked EVERY frame rather than on the `Started` event, because the very first player turn
        // begins during level load -- before `load_debug` has had a chance to set the flag -- and a
        // run started that way would sit on the player's turn forever. Debug seam only; see
        // `Self::autoturn`.
        if self.autoturn && self.current_turn_side() == Some(turn::Side::Player) {
            self.turn_ring.end_turn_current();
        }
        self.refresh_combat_mode();
        // The ring is lifted out of the scene for the duration of the frame because a computer
        // side thinks WITH the scene: `SidePlayer::tick` takes `&mut dyn AiWorld`, and `GameScene`
        // is that world. Nothing inside the driver touches `turn_ring`, so the swap is invisible;
        // it is the borrow checker's price for the original's own arrangement, where the tree
        // reaches the world through globals.
        let mut ring = std::mem::take(&mut self.turn_ring);
        let out_of_combat = !self.combat_mode;
        let events = ring.frame(self, out_of_combat);
        self.turn_ring = ring;
        for event in events {
            match event {
                TurnEvent::Started { side } => match turn::Side::from_code(side) {
                    Some(started) => {
                        // Телеметрия headless-прогона: ход ПЕРЕШЕЛ к стороне.
                        self.note_trace("turn_start", None, None, format!("side={started:?}"));
                        // `HiddenMovementConfigurator` (`sub_5104A0`) hangs off exactly this
                        // event -- the mask is installed when a side's turn begins, and the
                        // player's own turn installs an empty one.
                        self.camera_mask = if started == turn::Side::Player {
                            hidden_movement::CameraMask::for_player_turn()
                        } else {
                            hidden_movement::CameraMask::for_computer_turn(
                                self.hidden_movement_checkboxes,
                            )
                        };
                        // M8 block 9: the SAME event the original hangs the curtain off.
                        // `ComputerPlayer`/`EnemyPlayer`/`CivilianPlayer` receive `{side, 0}` on
                        // their second vtable's slot 1 (`sub_5574D0`) and, when the side is their
                        // own, call `FormMgr::enter_hm` (`sub_550550`); the turn coming back to the
                        // player is `sub_556CA0`/`sub_557090` calling `FormMgr::enter_game`
                        // (`sub_550490`). This port has one listener instead of one per seat, and
                        // dispatches on the side code the ring reports -- the same two cases.
                        //
                        // `R5.6`: ветка игрока отсюда УБРАНА — `sub_550490` («enter_game»)
                        // зовётся не по событию, а КОГДА КОНЧИЛСЯ обход хода
                        // (`[ДИЗ 0x5570F1..0x5570FA]` внутри `sub_557090`, и второй раз в
                        // `sub_556CA0` для случая «отряда нет вовсе»). У порта обе двери ведут в
                        // [`Self::visit_player_turn_walk`], и занавес поднимается там же. На
                        // шипнутых данных это тот же самый кадр: реакций паники у порта нет, и
                        // обход укладывается в один тик ([`Self::player_turn_walk`]).
                        if started != turn::Side::Player {
                            self.forms.enter_hm(side, &mut self.screens);
                        }
                        self.last_progress_logged = -1.0;
                        self.begin_side_turn(started);
                        // A5: `on_start_turn`. Only the PLAYER's turn counts as one, and that
                        // is the original's own filter: the script observer `sub_556210` drops
                        // every side but 4 before a signal exists (`[ДИЗ]` `0x5563ca cmp dword
                        // ptr [eax], 4`). Details in
                        // `crate::logic::pol::runtime::PolRuntime::start_turn`'s own doc. Emitted
                        // AFTER `begin_side_turn` so that a script reading the world sees the turn
                        // already begun rather than half-begun.
                        if started == turn::Side::Player {
                            crate::logic::pol::runtime::with(&self.assets, |campaign| {
                                campaign.start_turn();
                            });
                            // ≙ событие `{2, 4, 0}` драйвера кольца (`sub_557150`
                            // вещает его перед баннером `game_new_turn`): наблюдатель музыки
                            // `sub_5102B0` гасит пик опасности — hold--; hold <= 0 → peak = 0.
                            self.music.on_player_turn_start();
                        }
                    }
                    None => eprintln!(
                        "kdr level {}: turn began for unregistered side code {side} -- no bodies \
                         restored",
                        self.level_name
                    ),
                },
                TurnEvent::Ended { side } => {
                    // Телеметрия headless-прогона: ход У стороны ЗАКОНЧИЛСЯ.
                    self.note_trace("turn_end", None, None, format!("side_code={side}"));
                    // Блок D: ПОХОДОВЫЙ тик менеджера эффектов — слот 6 (`0x4D71D0`) каждому
                    // живому эффекту плюс счётчики горящей земли (`sub_52E7A0`, поле `+8`, литерал
                    // `3`). Жизнь огня и развёрнутого снаряжения измеряется в ХОДАХ, и кадровый
                    // тик выше их не тронет.
                    //
                    // ⚠️ **Какое именно событие смены хода — не установлено.** Разведка называет
                    // `sub_557510`, но не говорит, зовут ли его на КАЖДУЮ смену стороны (так здесь)
                    // или раз за полный круг кольца. Разница — ровно во сколько раз дольше горит
                    // земля; выбрана «каждая смена стороны», потому что это буквальное чтение
                    // «смены хода» и потому что оно КОРОЧЕ: огонь, потухший рано, заметно менее
                    // разрушителен, чем огонь, оставшийся навсегда.
                    self.effects.turn_tick();
                    eprintln!(
                        "kdr level {}: turn ended for side code {side} (combat_mode={}, \
                         {} effect(s) live)",
                        self.level_name,
                        self.combat_mode,
                        self.effects.len(),
                    );
                    // `on_end_turn` — the mirror of the `Started` branch's `on_start_turn` and
                    // gated by the same instruction: the script observer `sub_556210` takes
                    // message `2` and rejects everything but side 4 (`[ДИЗ]` `0x5563ca cmp dword
                    // ptr [eax], 4`), then routes phase `1` to `sub_5C2150` → kind 5 (`[ДИЗ]`
                    // `0x5563e1`/`0x5563ea`). No shipped `.act` subscribes to it; see
                    // `crate::logic::pol::runtime::PolRuntime::end_turn` for why it is wired
                    // regardless.
                    if turn::Side::from_code(side) == Some(turn::Side::Player) {
                        crate::logic::pol::runtime::with(&self.assets, |campaign| {
                            campaign.end_turn();
                        });
                    }
                }
                TurnEvent::Message(message) => {
                    // ⚠️ `game_new_*_turn` still goes nowhere, and that is deliberate rather than
                    // unfinished. A5 gave the port a script engine, but these three messages are
                    // sent to the QUEST server's message port (session B's `qsend` side), not to
                    // the signal bus, and the driver sends none of them on the out-of-combat branch
                    // -- which is why `on_start_turn` hangs off `TurnEvent::Started` instead. See
                    // `crate::logic::pol::runtime::PolRuntime::start_turn`.
                    eprintln!("kdr level {}: script message {message}", self.level_name);
                }
            }
        }
        // M8 block 9, the other half of the wiring: the bar and the three-second re-assert.
        //
        // `FormMgr::set_progress` (`sub_5511D0`) is called by `ComputerPlayer::tick` (`sub_557040`)
        // with `done / total` off the behaviour tree -- which is exactly what
        // [`crate::logic::turn_ring::SidePlayer::progress`] already returns, and the ring has just
        // ticked the current side. `FormMgr::pump` (`sub_54F6E0`) is the once-a-frame form tick;
        // in the original it hangs off the application update, here off the same per-frame call.
        if let Some(progress) = self.turn_ring.current_progress() {
            self.forms.set_progress(progress);
        }
        // `R5.6` ≙ `HumanPlayer::tick` (`sub_557090`, слот 2 таблицы `0x693164`), который
        // `sub_557150` дёргает КАЖДЫЙ кадр у каждого места кольца. Между ходами игрока пятёрка
        // стоит на конце ([`Self::player_turn_walk`]), и тик тогда не делает ничего — ровно как у
        // оригинала, где сравнение с концом на вершине цикла выходит сразу.
        //
        // Стоит прямо перед [`Self::forms`]`.pump`, и обоснование здесь ТОЛЬКО порядковое:
        // `[ДИЗ 0x557138..0x557142]` `sub_54F6E0` — хвост того же `sub_557090`, за выходом из
        // цикла. Что она делает, разведка `R5.6` не читала (см. док
        // [`Self::advance_player_turn_walk`]); отождествление с насосом форм пришло из вехи `M8`,
        // и на месте вызова оно не держится.
        self.advance_player_turn_walk();
        self.forms.pump(self.clock_seconds, &mut self.screens);
        self.log_turn_progress();
    }

    /// The AI turn's completion fraction -- `sub_557040`'s own quotient, which the original
    /// draws as a progress bar (`HMForm`).
    ///
    /// **This port has no overlay over the 3D frame at all**, so it goes to the log. `GameScene`
    /// implements `GpuScene`, whose `render` returns a GPU frame and ignores the `TextRenderer` in
    /// its context; text in this project is drawn into a CPU canvas for a different KIND of scene
    /// entirely. Compositing one over a `GpuFrame` (or adding a wgpu text pass) is a RENDERER task,
    /// not a logic one -- see `HANDOFF.md`.
    ///
    /// Logged on a real change of a tenth, not per frame: a computer turn is hundreds of frames.
    pub(in crate::level::scene) fn log_turn_progress(&mut self) {
        let Some(progress) = self.turn_ring.current_progress() else {
            return;
        };
        if self.turn_ring.current_side_code() == Some(turn_ring::PLAYER_SIDE_CODE) {
            return;
        }
        let step = (progress * 10.0).floor() / 10.0;
        if (step - self.last_progress_logged).abs() < f32::EPSILON {
            return;
        }
        self.last_progress_logged = step;
        eprintln!(
            "kdr level {}: AI turn {:.0}% played out (side code {:?})",
            self.level_name,
            progress * 100.0,
            self.turn_ring.current_side_code(),
        );
    }

    /// An AI body walks a route. It is walked at NORMAL SPEED whether or not the mask shows
    /// it -- the mask decides only whether the camera follows.
    ///
    /// **This corrects M7.4, whose instant path was an invention.** That revision skipped the whole
    /// walk when the mask hid it, on the reasoning that "no `EntityFocus` is built, the activity
    /// never reports still busy, and the rest of the turn spins out inside one frame". Recon note
    /// `0x52AB50` disproves every step of that: `CameramanImp`'s slot 3 returns `nullptr` when the
    /// mask matcher refuses, the activity is then constructed with `a5 == 0` (recon `0x5BB5D0`,
    /// argument order taken off the disassembler), and the ONLY consequence is that the focus
    /// object's slot 2 is never called. The activity is queued, ticked and reported busy exactly as
    /// before. The original plays a hidden turn out in full; it just does not look at it.
    ///
    /// That invention is also the whole reason a live run showed sixteen patrolling bodies walking
    /// in the log while nothing moved on screen.
    pub(in crate::level::scene) fn start_ai_move(&mut self, body: usize, path: &[usize]) -> bool {
        // ⛔ `MASK_MOVE`, not `MASK_MOVE_PLAYER` — and the difference is visible on screen: `0x3A7`
        // has no `0x10`, so an AI walk builds no `PathShowDrv` and lights no grey route. Every one
        // of the AI words the recon read (`0x3A7`/`0x227`/`0x27`/`0x47`/`0x42`) lacks the bit
        // ([ДИЗ], `docs/audit/recon-path-preview.md` §2.5).
        self.start_move_along(body, path, activity::MASK_MOVE)
    }

    /// Queue a `RotateActivity` -- turn `body` on the spot to face `target`.
    ///
    /// `thinkAttack` does this instead of shooting whenever the body is not aimed yet
    /// (`sub_59CEB0`: `sub_5B81F0(&v53, this+60, 0x87)` on the `else` of the `AIM_EPSILON` test),
    /// which is why an AI body in the original visibly turns before it fires.
    ///
    /// `false` when there is nothing to turn to (a missing body, or the two standing on the same
    /// spot so no heading can be derived) -- the caller then treats the turn as impossible rather
    /// than queueing an activity that can never finish.
    pub(in crate::level::scene) fn start_ai_turn(&mut self, body: usize, target: usize) -> bool {
        let Some(wanted) = self.facing_from_body_to(body, target) else {
            return false;
        };
        self.queue_rotation(body, wanted, activity::MASK_ROTATE_AIM)
    }

    /// `sub_5AE170`, in full: price the turn with [`movepoints::turn_cost`] (`sub_527830`), then
    /// build the `RotateActivity` around that price (`sub_5ADFC0` -> `sub_5BC980`).
    ///
    /// The order matters and is the original's: the cost is a SNAPSHOT taken against the heading the
    /// body has right now, before a single frame of turning has happened. The activity then spends
    /// that snapshot down ([`ActiveRotation::bill`]) instead of re-pricing the remaining angle every
    /// tick, which is the same "price once, spend the snapshot" shape `UpdateMPDrv` gives a walk
    /// (`crate::logic::movement::MovingBody`'s own doc).
    ///
    /// `mask` is the flag word the caller's `think*` passes to `sub_5AE170`; only bit `0` is read
    /// here, and it is what decides whether this turn is billed at all
    /// ([`ActiveRotation::billing_enabled`]).
    ///
    /// `false` when the body is gone -- there is then nothing to price and nothing to turn.
    pub(in crate::level::scene) fn queue_rotation(
        &mut self,
        body: usize,
        target_facing: f32,
        mask: u32,
    ) -> bool {
        let Some(placement) = self.try_body(body) else {
            return false;
        };
        let billing_mark = placement.facing_degrees.to_radians();
        // `sub_527830` at `sub_5AE170`'s call site. No `unit_inv.txt` means no threshold, so there
        // is no price to charge either -- reported as a free turn rather than an invented one.
        let (mp_reserve, billing_threshold) = match self.unit_inv {
            Some(unit_inv) => (
                i32::try_from(movepoints::turn_cost(
                    billing_mark,
                    target_facing,
                    &unit_inv,
                ))
                .unwrap_or(i32::MAX),
                unit_inv.turn_threshold_radians(),
            ),
            None => (0, 0.0),
        };
        let camera_follows = self.shows_move_of(body);
        if camera_follows {
            self.look_at_shown_activity(body);
        }
        self.active_rotation = Some(ActiveRotation {
            index: body,
            target_facing,
            camera_follows,
            mp_reserve,
            billing_mark,
            billing_threshold,
            billing_enabled: mask & 1 != 0,
        });
        true
    }

    /// The facing `from` would have if it looked at `to`, or `None` when either body is missing or
    /// they occupy the same spot.
    ///
    /// `thinkAttack` computes this with `atan2` and stores it in the node's `+60`; here it goes
    /// through [`crate::logic::facing::facing_from_heading`], the port's ONE conversion from a
    /// world heading into the stored facing convention.
    #[must_use]
    pub(in crate::level::scene) fn facing_from_body_to(
        &self,
        from: usize,
        to: usize,
    ) -> Option<f32> {
        let a = self.try_body(from)?.position;
        let b = self.try_body(to)?.position;
        let delta = glam::Vec2::new(b[0] - a[0], b[1] - a[1]);
        if delta.length_squared() <= f32::EPSILON {
            return None;
        }
        Some(facing::facing_from_heading(delta))
    }

    /// Is `body` already turned onto `target` closely enough to SHOOT?
    ///
    /// ⛔ This is `RealEntity` slot 23 ([`crate::logic::activity::is_shot_aligned`], **3 degrees, a
    /// dot product**) — not `thinkAttack`'s own six-degree gate, which this used to call. The two
    /// are different tests answering different questions, and the identical name they carry in the
    /// port's vocabulary is what hid the swap. A body with no derivable heading to its target counts
    /// as aimed, so a degenerate pair cannot deadlock the turn.
    ///
    /// Same slot for a person and for a vehicle: slot 23 is `[inherited from RealEntity]` in both
    /// `Person` and `Vehicle`, so a drone aims by exactly this rule too.
    #[must_use]
    pub(in crate::level::scene) fn is_aimed_at(&self, body: usize, target: usize) -> bool {
        let Some(wanted) = self.facing_from_body_to(body, target) else {
            return true;
        };
        let Some(placement) = self.try_body(body) else {
            return true;
        };
        activity::is_shot_aligned(placement.facing_degrees.to_radians(), wanted)
    }

    /// Queue one leg of the look-round sweep -- `thinkLookRound`'s own `RotateActivity`
    /// (`sub_59E110`, mask `0x187`).
    ///
    /// The three legs and their angles are the engine's, read out of the image:
    ///
    /// | leg | target facing | constant |
    /// |---|---|---|
    /// | `0` | current facing + 2pi/3 | `0x69609C` = `2.0943952` |
    /// | `1` | REMEMBERED facing + 4pi/3 | `4.1887903` |
    /// | `2` | the remembered facing itself | -- |
    ///
    /// The origin is captured on leg `0` and kept in [`Self::sweep_origin`] until the sweep ends,
    /// because legs `1` and `2` are measured from where the body STARTED, not from where it is
    /// now -- adding to the live facing each time would walk the body around in a circle instead of
    /// bringing it home.
    ///
    /// `false` when the body is gone.
    pub(in crate::level::scene) fn start_sweep_leg(&mut self, body: usize, leg: u32) -> bool {
        let Some(placement) = self.try_body(body) else {
            self.sweep_origin.remove(&body);
            return false;
        };
        let current = placement.facing_degrees.to_radians();
        let origin = if leg == 0 {
            self.sweep_origin.insert(body, current);
            current
        } else {
            // A missing origin means the sweep started before this body was tracked (a reload, or a
            // node restored mid-sweep): fall back to where it stands rather than refusing the leg.
            *self.sweep_origin.entry(body).or_insert(current)
        };
        let target_facing = match leg {
            0 => activity::normalize_angle(origin + activity::SWEEP_FIRST_LEG),
            1 => activity::normalize_angle(origin + activity::SWEEP_SECOND_LEG),
            _ => activity::normalize_angle(origin),
        };
        if leg >= 2 {
            // Last leg: nothing after this reads the origin.
            self.sweep_origin.remove(&body);
        }
        self.queue_rotation(body, target_facing, activity::MASK_ROTATE_SWEEP)
    }

    /// One frame of [`Self::active_rotation`] -- the `RotateActivity`'s own tick
    /// (`sub_5BCBC0`, vtable `0x697F50` slot 1).
    ///
    /// Turning uses the same [`crate::logic::movement::step_turn`] a walk's own turn-in-place leg
    /// does, so an AI body turns at exactly the rate a walking body does. When it lands, the
    /// activity is dropped, which is what frees the node to act on the next frame.
    ///
    /// # The turn is BILLED here (P0-8, 2026-08-08)
    ///
    /// Until this revision a turn cost the body nothing at all: the activity existed, the price
    /// existed ([`movepoints::turn_cost`]), and the two had never been introduced -- that function
    /// had no caller outside its own tests, which is exactly the "written, proven, never wired"
    /// defect `docs/06-spec-driven-porting.md` exists for.
    ///
    /// Both halves of `sub_5BCBC0`'s billing are reproduced, in [`ActiveRotation::bill`]: one point
    /// per threshold crossing while the body swings (the original's `UpdateMPDrv` link,
    /// `sub_5BF9F0`), and the unspent remainder of the reserve on the tick the turn lands
    /// (`sub_5BCB50` with a negated argument). The deduction itself goes through
    /// [`movepoints::spend_mp`] -- the port's ONE deduction seam, which already carries the clamp at
    /// zero and the `sub_5C3800` "MP accounting is off" gate, so no second one is opened here.
    ///
    /// Consequence worth stating out loud: the total a completed turn costs is exactly
    /// [`movepoints::turn_cost`], and the clamp means a body cannot pay more than it has.
    pub(in crate::level::scene) fn advance_active_rotation(&mut self, dt: f32) {
        let Some(rotation) = self.active_rotation.as_ref() else {
            return;
        };
        let index = rotation.index;
        let target_facing = rotation.target_facing;
        let camera_follows = rotation.camera_follows;
        let Some(placement) = self.try_body(index) else {
            // The body left the level mid-turn: the activity has nothing to drive.
            self.active_rotation = None;
            return;
        };
        let current = placement.facing_degrees.to_radians();
        let (next, reached) = movement::step_turn(current, target_facing, dt, self.anispeed);
        // ⛔ Through the seam, never by hand -- see [`Self::set_body_facing`]. A bare assignment here
        // is exactly what left a drone shooting sideways for a whole milestone.
        self.set_body_facing(index, next);
        // `sub_5BCBC0` reads the body's heading back out of the entity and bills against it -- so
        // the angle billed is the one the body ACTUALLY reached this tick, never the target.
        let spent = self
            .active_rotation
            .as_mut()
            .map_or(0, |rotation| rotation.bill(next, reached));
        if spent > 0 {
            let combat_mode = self.combat_mode;
            if let Some(current_mp) = self
                .try_body_mut(index)
                .and_then(|placement| placement.current_mp.as_mut())
            {
                *current_mp = movepoints::spend_mp(*current_mp, spent, combat_mode);
            }
            // A smaller budget means a smaller reachable area: the cached move-range overlay was
            // built against the pre-turn balance, exactly as after `Self::set_stance` bills a pose.
            self.invalidate_move_range();
        }
        if reached {
            let (name, left) = self.try_body(index).map_or(("?", None), |placement| {
                (placement.sys_name.as_str(), placement.current_mp)
            });
            eprintln!(
                "kdr level {}: TURNED body #{index} {name:?} {:.1} -> {:.1} deg (camera={}, \
                 {spent} MP on this last tick, {left:?} MP left)",
                self.level_name,
                current.to_degrees(),
                next.to_degrees(),
                if camera_follows { "follows" } else { "hidden" },
            );
            self.active_rotation = None;
        }
    }

    /// Now driven by a [`TurnEvent::Started`]: restores the movement points of every body
    /// on the side whose turn just began ([`turn::mp_restore`] -- `sub_530710`'s step 1) and runs
    /// the rest of the start-of-turn handler for the same bodies (turn26: шаги 2a мораль
    /// `fibre*10`, 2b периодический урон `person+0xC4` с досрочным выходом через смерть,
    /// 4 коррекция МП `person+0xE8` через [`crate::logic::movepoints::spend_mp`], повторная
    /// проверка пустого пула; разбор по инструкциям — `recon/annotations/kdgame-turn26.jsonl`,
    /// что НЕ переносится и почему — спека `docs/superpowers/specs/2026-09-07-turn-steps-2-6.md`).
    ///
    /// The restore is a real write into a real live balance ([`PopulationPlacement::current_mp`]),
    /// and it is an **assignment**, not an addition -- `sub_51FCC0` stores
    /// `max(0, sub_5165F0(person))` outright, so a body that ended its turn with MP to spare does
    /// NOT start the next one with more than a fresh turn's worth. Unlike the deduction side, the
    /// refill has no combat gate at all (recon note `0x51FCC0`): MP are handed out even out of
    /// combat.
    ///
    /// # `R5.5`/KDR-36: у `sub_5573C0` ДВА прохода, и оба здесь
    ///
    /// `[ДИЗ 0x55743E..0x55744B]` — второй проход заходит только при стороне `4` и берёт тройку
    /// `(0x200, 0xFF, 0x3B0000)`, то есть ОДНУ ТЕХНИКУ любой стороны; тело цикла пополняет очки
    /// САМОЙ машине при ненулевой вместимости прототипа (`VehicleInfo.capacity`). ⚠️ Прежняя
    /// запись «машинам с ЧУЖИМ экипажем» была ошибкой разведки: vft[7] техники возвращает её же
    /// (`sub_514BB0: mov eax, ecx; ret`), а `прототип+0x5C` — вместимость
    /// (`docs/audit/2026-09-08-kdr25-kdr36-second-pass.md` §1–§2). Реализация — в теле
    /// [`Self::begin_side_turn`] ниже; пул техники — [`PopulationPlacement::current_mp`] +
    /// [`PopulationPlacement::movement`] (M9), читатели у пула появились вместе с KDR-144
    /// (езда/посадка).
    pub(in crate::level::scene) fn begin_side_turn(&mut self, started: turn::Side) {
        let restored = {
            // `R5.5`, проход №1: обход реестра тройкой `(0x700, сторона, 0x3B0000)`.
            //
            // `[ДИЗ 0x5573E1..0x5573EF]` внутри `sub_5573C0`:
            //
            // ```text
            // 0x5573e1  push 0x3b0000        ; где -- не сужать
            // 0x5573e6  push [ebp-0x48]      ; чей -- СТОРОНА ЭТОГО ИГРОКА, поле *(this-4)
            // 0x5573e9  push 0x700           ; вид -- все три, техника в том числе
            // 0x5573ef  call 0x5205f0
            // ```
            //
            // Сторона здесь — не литерал, а поле объекта стороны, и `[ДИЗ 0x55743E]` ниже её
            // сравнивают с четвёркой (`cmp dword ptr [eax-4], 4`), чтобы решить, делать ли второй
            // проход. Маской ходит пока только сторона игрока; прочие идут прежней дорогой,
            // строкой команды (ветка `else`).
            //
            // **`R7`: развилка сложена, обе стороны ходят МАСКОЙ.** До этой задачи маской
            // отбирался только отряд игрока, а компьютерные стороны — строкой команды
            // `PopulationPlacement::team` со страховкой `!is_gone()`. Оба отличия от оригинала были
            // записаны и оба сняты здесь: сторона в маске — не литерал, а поле объекта стороны
            // (`[ДИЗ 0x5573E6: push [ebp-0x48]]`), то есть один и тот же проход обслуживает все
            // стороны, а страховки по здоровью у `sub_5573C0` нет ни одной инструкцией.
            //
            // ⛔ **Проверки `!is_gone()` здесь больше нет, и это снятое условие, а не потерянное.**
            // У самого `sub_5573C0` фильтра по здоровью нет ни одного: `[ДИЗ 0x5573EF..]` между
            // шагом итератора и `call 0x527570` не читается ни здоровья, ни чего-либо ещё.
            //
            // ⚠️ **Снятие держится не на «мёртвых в реестре не бывает».** Смерть снимает запись
            // ТОЛЬКО при согласии стратегии гибели (`[ДИЗ 0x518C28]`, [`Self::retire_dead_body`]),
            // а `FeralCarDeathStrategy` отвечает `0` (`[ДИЗ 0x582164: xor al,al]`) — такая
            // сущность после гибели в реестре ОСТАЁТСЯ, и обход её выдаёт. Оригинал её тоже
            // выдаёт и тоже пополняет; это перенос, а не дыра, и он держится проверкой
            // `a_dead_body_is_out_of_the_game`. Пополнение всё-таки не доходит до тела, снятого
            // `disappear` или смертью с согласившейся стратегией, — но по той причине, что записи
            // нет вовсе (`sub_51F590`, задача `R4c`), а не по здоровью.
            let bodies = self
                .entities
                .walk(registry::ANY_KIND, started.code(), registry::ANY_PLACE)
                .map(|(number, entry)| {
                    (
                        number,
                        entry
                            .payload()
                            .placement()
                            .movement
                            .as_ref()
                            .map(|movement| movement.turn_start_mp),
                    )
                });
            turn::mp_restore(bodies)
        };
        let restored_total: i64 = restored.iter().map(|&(_, mp)| i64::from(mp)).sum();
        // `sub_51FCC0`: an ASSIGNMENT into the live balance (this method's own doc) -- whatever the
        // body had left over is overwritten, never added to.
        for &(index, mp) in &restored {
            if let Some(placement) = self.try_body_mut(index) {
                placement.current_mp = Some(mp);
            }
        }
        // **`R5.5`/KDR-36, проход №2** — `[ДИЗ 0x55743E..0x557451]`: идёт ТОЛЬКО на стороне
        // игрока и берёт тройку `(0x200, 0xFF, 0x3B0000)` — ОДНУ ТЕХНИКУ любой стороны:
        //
        // ```text
        // 0x55743e  cmp  dword ptr [eax-4], 4    ; это сторона игрока?
        // 0x557442  jne  выход
        // 0x557444  push 0x3b0000 / push 0xff / push 0x200
        // 0x55744b  call 0x5205f0
        // ```
        //
        // Тело цикла (`[ДИЗ 0x557484..0x5574B0]`): «экипаж» (vft[7]) у техники — сама машина
        // (`sub_514BB0: mov eax, ecx; ret`), сторона её слова не равна 4, а `прототип+0x5C`
        // (`VehicleInfo.capacity`, `sub_4714E0`) не нулевой → `sub_527570` пополняет очки хода
        // САМОЙ МАШИНЕ из колонки `movepoints` (`VehicleInfo+0x54`), SET-формой `sub_51FD00`.
        //
        // Пул техники у порта — пара [`PopulationPlacement::current_mp`] +
        // [`PopulationPlacement::movement`] (M9: `vehicle_movement`, `turn_start_mp` = колонке
        // `movepoints`); гейт вместимости — [`PopulationPlacement::carrier_capacity`]. Бит-гард
        // `0x100000` («не трогать очки хода», `sub_51FD00`) у порта не заведён и писателя не
        // имеет — хранить его нечем, записано в `KNOWN_DIVERGENCES.md`.
        if started == turn::Side::Player {
            let vehicles: Vec<usize> = self
                .entities
                .walk(
                    registry::KIND_VEHICLE,
                    registry::ANY_TEAM,
                    registry::ANY_PLACE,
                )
                .map(|(number, _)| number)
                .collect();
            for number in vehicles {
                let foreign = self
                    .entities
                    .entry(number)
                    .is_some_and(|entry| entry.word().team() != registry::TEAM_PLAYER_SQUAD);
                if !foreign {
                    continue;
                }
                let Some(payload) = self.entities.payload(number) else {
                    continue;
                };
                if payload.placement().carrier_capacity == 0 {
                    continue;
                }
                let refill = payload
                    .placement()
                    .movement
                    .as_ref()
                    .map(|movement| movement.turn_start_mp);
                if let (Some(mp), Some(placement)) = (refill, self.try_body_mut(number)) {
                    placement.current_mp = Some(mp);
                }
            }
        }
        // turn26: шаги 2-6 `sub_530710` — тот же обход, в его же порядке, по телу на итерацию.
        // Оригинал делает все шаги ОДНОГО тела подряд до следующего (визитер `sub_527570` зовёт
        // `sub_530710` на каждое тело отдельно); здесь шаг 1 идёт пачкой выше, шаги 2-6 — пачкой
        // здесь: ни один шаг не читает чужое тело, наблюдаемая разница только внутри одного тела,
        // а внутри него порядок буквальный. `walk` повторяется второй раз ради того же порядка.
        let in_combat = self.combat_mode;
        let walked: Vec<usize> = self
            .entities
            .walk(registry::ANY_KIND, started.code(), registry::ANY_PLACE)
            .map(|(number, _)| number)
            .collect();
        for index in walked {
            // (died, morale_note, burn_note, acc_recover, regen_note) — заметки для телеметрии/хвостов,
            // снаружи займа placement.
            let (died, morale_note, burn_note, acc_recover, regen_note) = {
                // ВХОДНОЙ СТОРОЖ `[ДИЗ 0x530733..0x530741]`: пула нет или HP уже 0 — тихий
                // возврат из всего обработчика тела (je 0x530991, обычный эпилог) — БЕЗ смерти:
                // убитое до своего хода тело своих шагов не получает, но и не «умирает повторно».
                let Some(placement) = self.try_body_mut(index) else {
                    continue;
                };
                let Some(mut health) = placement.health else {
                    continue;
                };
                if health.is_dead() {
                    continue;
                }
                let mut morale_note = None;
                let mut burn_note = None;
                let mut acc_recover: Option<i32> = None;
                let mut regen_note: Option<(i32, [f32; 3], crate::logic::health::Health)> = None;
                let mut died = false;
                // ШАГ 2a `[ДИЗ 0x530765..0x5307b3]`: мораль ниже потолка — прибавить
                // `(int)(fibre * 10.0f)` (`sub_514480` = `Experience::apply_morale_delta`,
                // зажим `0..=morale_max` и сообщение 0xE; боевого гейта у неё нет — и здесь нет).
                if let Some(exp) = placement.experience.as_mut() {
                    if exp.morale < exp.morale_max {
                        let gain = (placement.fibre * 10.0) as i32;
                        exp.apply_morale_delta(gain);
                        morale_note = Some((gain, exp.morale));
                    }
                }
                // ШАГ 2b `[ДИЗ 0x5307b8..0x530835]`: периодический урон `person+0xC4` с минусом
                // в `sub_5142C0` (единственный писатель HP), штраф-слоты `sub_526B50`, запись
                // {amount, тип 6 = flame}. ⚠️ В `sub_526B50` оригинал подаёт НОМИНАЛЬНУЮ
                // величину `+0xC4` (`[0x530809: mov esi,[ebp-0x20]` — до клампа HP), не
                // фактически срезанную клампом дельту; `apply` — та самая сигнатура
                // `sub_526B50`, знак уже оригинальный (урон — положительным). Пропорциональная
                // половина rescale (`sub_526BE0`) не переносится: каналы точности
                // `пул+0x28/+0x34` порт не ведёт (спека шага 4).
                if placement.periodic_damage != 0 {
                    health.apply_delta(-placement.periodic_damage);
                    placement
                        .stat_penalties
                        .apply(placement.periodic_damage, health.current == health.max);
                    placement.health = Some(health);
                    died = health.is_dead();
                    burn_note = Some((placement.periodic_damage, health.current));
                }
                if !died {
                    // ШАГ 2 §2.2 (контракт 11.09) `[ПСК sub_530710]`: точность получает
                    // `H[65] + min(config_recovery, H[68])` через тот же писатель `sub_518C80`,
                    // что снимал штраф; долг H[68] уменьшается на восстановленную часть
                    // (правило сдвига `sub_51FED0`: «прежний долг минус recovery», остаток
                    // переходит). переносится ДОЛГОВАЯ половина —
                    // `H[68]`, одно число ([`PopulationPlacement::run_accuracy_debt`], так что
                    // «вернуть каналу» = уменьшить долг). Слагаемое `H[65]` — голова очереди
                    // электрического урона (`sub_514350`): у порта этих очередей нет, читается
                    // пустая. Лимит — `accuracy::ACCURACY_RECOVERY_LIMIT` (PE `0x703EF4` = 20).
                    // Позиция шага — оригинальная: после периодического урона (шаг 1) и до
                    // расхода MP (шаг 4); смерть на шаге 1 шаг 2 не получает.
                    if placement.run_accuracy_debt > 0 {
                        let recover = crate::logic::accuracy::ACCURACY_RECOVERY_LIMIT
                            .min(placement.run_accuracy_debt);
                        placement.run_accuracy_debt -= recover;
                        acc_recover = Some(recover);
                    }
                    // ШАГ 3 `[ДИЗ 0x530836..0x53087c]` — стоячие модификаторы точности — НЕ
                    // переносится: каналы `пул+0x28`/`пул+0x34` не моделируются, писателей
                    // полей-источников снимков (+0xD0/+0xDC/+0xF4) разведка не нашла
                    // (UNRESOLVED, заметка 0x530710). Разбор — в спеке turn26.
                    //
                    // ШАГ 4 `[ДИЗ 0x530881..0x530897]`: `person+0xE8` с минусом в `sub_518DF0` —
                    // ТОТ ЖЕ пул+0x0C, что заливал шаг 1, тот же шов `spend_mp`: боевой гейт и
                    // зажим нулём внутри. Сдвиг снимков `sub_51FED0` и рассылка `sub_5299B0`
                    // после неё не переносятся — их потребители в этом теле не переносимы.
                    if let Some(mp) = placement.current_mp {
                        placement.current_mp = Some(crate::logic::movepoints::spend_mp(
                            mp,
                            placement.mp_correction,
                            in_combat,
                        ));
                    }
                    // ШАГ 6, повторная проверка `[ДИЗ 0x530905..0x53091b]`: HP == 0 ->
                    // тот же трамплин смерти. Сегодня структурно мертва (после шага 2b HP в этом
                    // обработчике не меняется), сохранена как форма оригинала — перед ней в
                    // оригинале стоит и триггер стоячей клетки (клетка+44), мёртвый во всей
                    // поставке (заметка 0x5B54F0: писателя поля нет во всём .text).
                    died = placement.health.is_some_and(|h| h.is_dead());
                    // ШАГ 7 ≙ КОНЕЦ `sub_530710`
                    // `[ДИЗ 0x530933..0x53098D]` (контракт §1.2): регенерация — накопленный
                    // бонус `A[19]` подаётся в ЕДИНСТВЕННОГО писателя HP `sub_5142C0`
                    // ([`Health::apply_delta`], общий кламп 0..=max), фактическая дельта
                    // (`actual`) решает, быть ли сообщению/эффекту и пересчёту ранений.
                    // Это НЕ расход аптечки и НЕ rescale от `sub_526BE0` — источник
                    // накопленный; живой писатель канала — установка health-импланта
                    // ([`Self::apply_implant_writer`], type 2). Доза не сгорает.
                    if !died && placement.regeneration != 0 {
                        let before = health.current;
                        health.apply_delta(placement.regeneration);
                        let actual = health.current - before;
                        if actual != 0 {
                            // Заметка наружу, потому что сообщение/эффект/раны требуют `&self`
                            // ([`Self::announce_healing`], [`StatPenalties`]) — порядок
                            // оригинала `sub_529C10` → `sub_526BE0` → `sub_526B50(-actual)`
                            // воспроизводится после займа placement.
                            placement.health = Some(health);
                            regen_note = Some((actual, placement.position, health));
                        }
                    }
                }
                (died, morale_note, burn_note, acc_recover, regen_note)
            };
            if let Some((gain, morale)) = morale_note {
                self.note_trace(
                    "morale",
                    None,
                    Some(index),
                    format!("delta={gain} morale={morale}"),
                );
            }
            if let Some((amount, hp)) = burn_note {
                self.note_trace(
                    "turn_burn",
                    None,
                    Some(index),
                    format!("periodic={amount} hp={hp}"),
                );
            }
            // Хвост шага 2 — телеметрия. Клампы/событие 0xF писателя
            // `sub_518C80` недостижимы (см. [`PopulationPlacement::effective_accuracy`]).
            if let Some(recover) = acc_recover {
                let debt = self.body(index).run_accuracy_debt;
                self.note_trace(
                    "turn_accuracy_recover",
                    None,
                    Some(index),
                    format!("recover={recover} debt={debt}"),
                );
            }
            // Хвост шага 7 — порядок буквальный по §1.2:
            // `sub_529C10` (сообщение+эффект) → `sub_526BE0` (rescale каналов — п.24
            // аудита: ПОРТ ИХ ВЕДЁТ, [`Self::wound_channels_after_health_change`]) →
            // `sub_526B50(H, -actual)` (раны, знак оригинала: лечение идёт с минусом,
            // [`StatPenalties::after_health_change`] его разворачивает).
            if let Some((actual, at, health)) = regen_note {
                self.announce_healing(at);
                if let Some(placement) = self.try_body_mut(index) {
                    placement.stat_penalties.after_health_change(actual, health);
                }
                // п.24: лечение возвращает каналы той же долей (`sub_526BE0`, +Δ).
                self.wound_channels_after_health_change(index, actual, health);
                self.note_trace(
                    "turn_regen",
                    None,
                    Some(index),
                    format!("healed={actual} hp={}", health.current),
                );
            }
            if died {
                // `[ДИЗ 0x530917..0x53091b]` `sub_518BC0(тело, 0)` — «die(X)» без убийцы:
                // досрочный return из всего обработчика тела (ret 4, не break) — шаги 4-6 и
                // LABEL_19 этого тела пропускаются; остальные тела обход продолжает.
                self.retire_dead_body(index, false, None);
            }
        }
        // A refilled anchor makes the cached move-range overlay stale (it was built against the
        // pre-refill budget) without moving its hex, so the cache has to be dropped by hand -- see
        // `Self::grid_overlay_layers`'s own "when `front` is rebuilt" section.
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        // The LIVING count, so the line stops claiming 21 enemies on a map where several are
        // already dead.
        let side_body_count = self
            .bodies()
            .filter(|(_, placement)| {
                turn::side_of_team(&placement.team) == Some(started) && !placement.is_gone()
            })
            .count();
        // One loud banner per turn. A live run's log is hundreds of lines of walks and
        // fractions with nothing separating one turn from the next, and reading it back meant
        // counting `turn begins` by eye.
        self.turn_counter += 1;
        eprintln!(
            "\n================ TURN {:>3}  |  {started:?}  |  {side_body_count} bodies, \
             {} refilled ({restored_total} MP)  |  combat_mode={} ================",
            self.turn_counter,
            restored.len(),
            self.combat_mode,
        );
        if started == turn::Side::Player {
            self.open_player_turn_walk();
        }
    }

    /// **`R5.6`, вторая половина `sub_557510`** — построить пятёрку итератора, положить её в
    /// поле и сделать ПЕРВЫЙ шаг (`sub_556CA0`).
    ///
    /// `[ДИЗ 0x557555..0x55758E]`, порядок буквальный:
    ///
    /// ```text
    /// 0x557555  push 0x3b0000      ; где -- не сужать
    /// 0x55755a  push [edi-4]       ; чей -- МОЯ команда, поле объекта +4
    /// 0x55755d  push 0x700         ; вид -- все три
    /// 0x55756d  call 0x5205f0      ; begin
    /// 0x557576  lea  ecx,[edi+4]   ; ...и пятёрка КОПИРУЕТСЯ В ПОЛЯ ОБЪЕКТА
    /// 0x55758e  call 0x556ca0      ; первый шаг
    /// ```
    ///
    /// Стоит ПОСЛЕ пересчёта очков хода, потому что `sub_557510` первым делом зовёт базовую
    /// версию `sub_5573C0` (`[ДИЗ 0x557524]`), а это и есть [`Self::begin_side_turn`].
    ///
    /// ⚠️ Маска «чей» здесь `0x04` по той же причине, что и в [`Self::player_squad_people`]: поле
    /// `объект+4` у `HumanPlayer` — команда игрока. Вид при этом `0x700`, а не `0x100`: обход хода
    /// берёт и технику отряда тоже.
    pub(in crate::level::scene) fn open_player_turn_walk(&mut self) {
        self.player_turn_walk = self.entities.begin(
            registry::ANY_KIND,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        );
        // `sub_556CA0` — тело ОДНОГО шага, ровно то же, что и в цикле кадра, только без
        // продвижения курсора: `sub_5205F0` уже поставил его на первую подходящую запись.
        self.visit_player_turn_walk();
    }

    /// **`R5.6` ≙ `sub_557090`, тик кадра `HumanPlayer` (слот 2 таблицы `0x693164`).**
    ///
    /// `[ДИЗ 0x557090..0x55714C]` — цикл с вершиной `0x5570A0`:
    ///
    /// ```text
    /// вершина:
    ///   если (пятёрка == конец)   -> выход          ; 0x5570BE
    ///   если (sub_5AD010() != 0)  -> выход          ; 0x5570C7 -- реакция ещё играет
    ///   sub_513AF0(&пятёрка)                        ; 0x5570CC -- ОДИН шаг
    ///   если (пятёрка == конец) { sub_550490(...,1); jmp вершина }   ; 0x5570FF
    ///   иначе                    { тело шага;        jmp вершина }   ; 0x557133
    /// ```
    ///
    /// ⛔ **Оба хвоста возвращаются на вершину**, поэтому «одна запись за кадр» — неверное чтение
    /// (разбор в доке поля [`Self::player_turn_walk`]). Здесь повторена та же развилка, включая
    /// то, что «занято» спрашивается ДО шага, а конец — дважды: на вершине и сразу после шага.
    ///
    /// ⚠️ **Про хвост `sub_54F6E0` разведка `R5.6` установила ровно одно: он стоит хвостом
    /// `sub_557090`** — `[ДИЗ 0x557138..0x557142]` `sub_54F6E0(sub_54F5D0(), аргумент_тика)` за
    /// выходом из цикла. ЧЕМ она является, тот же отчёт помечает непрочитанным
    /// (`docs/audit/2026-08-24-registry-08-state-bits-and-player-turn.md`, таблица «что осталось
    /// непрочитанным»). Отождествление с насосом форм взято НЕ отсюда, а из вехи `M8`:
    /// `docs/audit/recon-hm-curtain.md:176` читает её тело `[ДИЗ]` — «занят `+4` — гоняем его,
    /// иначе `current->tick(out)`», — и там же лежит разбор `recon-ingame-menu.md:180`. У порта
    /// это [`Self::forms`]`.pump`, и зовётся оно отдельной строкой в [`Self::pump_turn_ring`];
    /// повторять его здесь незачем — вызов на кадр один.
    pub(in crate::level::scene) fn advance_player_turn_walk(&mut self) {
        loop {
            if self.player_turn_walk.is_end() {
                return;
            }
            // `sub_5AD010` — и вопрос, и отцепление: при отсутствии играющей реакции она
            // отписывается от тела и обнуляет своё поле ([`panic::PanicPlayer::busy`]).
            if self.panic_player.busy(false) {
                return;
            }
            self.player_turn_walk.step(&self.entities);
            self.visit_player_turn_walk();
        }
    }

    /// Тело одного шага обхода хода — общее у `sub_556CA0` и у цикла `sub_557090`.
    ///
    /// `[ПСК 0x556CA0]`, 116 байт, и ровно эта же четвёрка строк стоит внутри `sub_557090`
    /// (`[ДИЗ 0x5570F1..0x55712E]`):
    ///
    /// ```text
    /// если (пятёрка == конец)  ->  sub_550490(FormMgr, 1)            ; «ход отдан игроку»
    /// иначе                    ->  sub_5AD060(*текущая);             ; тело -- объекту паники
    ///                              если sub_5ACFE0(): sub_550B40(FormMgr, слот5(текущая));
    ///                              sub_5AD010();
    /// ```
    ///
    /// **Гейта «своё ли это тело» здесь НЕТ, и он не нужен.** Обход идёт маской
    /// `(0x700, моя команда, 0x3B0000)` — каждая выданная запись УЖЕ своя (задача `R5.6`).
    ///
    /// **(решение владельца 2026-09-09): это ЕДИНСТВЕННАЯ дверь паники.** `sub_550B40`
    /// — доказано дизассемблером — строит по ключам `aiu_*_panic` СТРОКУ «%s в панике/шоке/
    /// ярости» и кладёт её в ленту сообщений (`sub_492000` + синглтон `dword_70D7B8`); никакого
    /// экрана этот вызов не поднимает, а в поставке КДР `PanicScreen.txt` отсутствует (есть
    /// только в стоке `datavz`). Прежняя портовая вторая дверь — оценка «по попаданию»
    /// («Блок F-b») — снята тем же решением: оригинал оценивает панику ТОЛЬКО в начале хода.
    ///
    /// ⚠️ Побочное следствие второй двери: [`Self::open_screen`] при незагруженном экране печатает
    /// игроку строку, и отсюда она может пойти на каждом ходу, а не раз на попадание. На шипнутой
    /// поставке путь недостижим — `datavz/Scripts/Interface/PanicScreen.txt` в ней есть и грузится
    /// (проверено `in_game_screens.contains_key("PanicScreen")` на настоящем `h_house`), — но у
    /// модификации без этого файла строка пойдёт потоком.
    pub(in crate::level::scene) fn visit_player_turn_walk(&mut self) {
        let Some(number) = self.player_turn_walk.slot() else {
            // `sub_550490(FormMgr, 1)` — обход кончился, занавес поднят, ход у игрока.
            self.forms.enter_game(&mut self.screens);
            return;
        };
        // `sub_556CA0` целиком — `sub_5AD060` (оценка селектора + assign), при
        // поведении — `sub_550B40` (СТРОКА В ЛЕНТУ сообщений, не экран), затем `sub_5AD010`.
        // Оценка и строка живут в [`Self::refresh_panic`]; `None` (нет морали/таблицы/тела)
        // читается как `Normal`, как и у `AiSide::panic_gate`.
        let state = AiWorld::refresh_panic(self, number).unwrap_or(panic::PanicState::Normal);
        self.panic_player.assign(number, state);
        // `sub_5AD010()` последней строкой шага — то самое отцепление.
        self.panic_player.busy(false);
    }

    /// The side whose turn it currently is -- [`Self::turn_ring`]'s own read, for a
    /// test/capture that wants to assert turn order without going through [`Self::on_event`].
    /// `None` before the driver's sentinel frame, and for a side code no [`turn::Side`] names.
    #[must_use]
    pub fn current_turn_side(&self) -> Option<turn::Side> {
        self.turn_ring
            .current_side_code()
            .and_then(turn::Side::from_code)
    }
}
