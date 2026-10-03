//! Тактика: походка, стойка, поза и режим огня.

use crate::level::scene::*;

impl GameScene {
    /// `sub_56B3F0`/`sub_56B530`/`sub_56B440`: the three fire-mode buttons SET a mode, where this
    /// port's own key only cycled through them.
    ///
    /// Гейт ТОЛЬКО у кнопки очереди: `sub_573180` перед постановкой режима спрашивает
    /// `sub_53BBB0` (`qty_in_auto_shot > 1`, ≙ [`crate::logic::shot::burst_available`]) —
    /// у кнопок Aimshot/Snapshot проверки нет вовсе. Прежняя редакция ставила режим без
    /// гейта: однозарядный ствол оказывался в очереди и отказывал выстрел целиком
    /// (живой баг «взял винтовку — shot rejected: ModeUnavailable»). Режим не меняется,
    /// причина — в техническую диагностику.
    pub(in crate::level::scene) fn set_selected_fire_mode(&mut self, mode: accuracy::FireMode) {
        let Some(index) = self.selected else {
            return;
        };
        if mode == accuracy::FireMode::Autoshot {
            let burst = self.try_body(index).is_some_and(|placement| {
                Self::body_weapon(placement, &self.item_tables)
                    .is_some_and(|(weapon, _ammo)| shot::burst_available(weapon))
            });
            if !burst {
                self.tech_note(
                    "очередь недоступна: у ствола qty_in_auto_shot <= 1 (sub_53BBB0) -- \
                     режим не изменён",
                );
                return;
            }
        }
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.fire_mode = mode;
    }

    /// **E2/E3:** ведёт ли игру скрипт прямо сейчас — ≙ `sub_5C2060()`, гейт 5 тракта
    /// «использовать». Наблюдаемый снаружи, потому что от него зависит, откроется ли прилавок.
    #[must_use]
    pub fn script_leads_the_game(&self) -> bool {
        crate::logic::pol::runtime::peek(
            crate::logic::pol::runtime::PolRuntime::script_holds_the_game,
        )
        .unwrap_or(false)
    }

    /// b: whether a body is currently walking ([`Self::active_movement`]).
    #[must_use]
    pub fn is_moving(&self) -> bool {
        !self.active_movements.is_empty()
    }

    /// `sub_545F70` applied to ONE placed body -- request a gait, get back what that body's
    /// gait actually became ([`movepoints::GaitChange`]), with `sub_514A70`'s veto already applied
    /// ([`PopulationPlacement::can_run`]).
    ///
    /// A real change does three things beyond writing the field, all of them the port's stand-in for
    /// the events the original broadcasts:
    ///
    /// 1. **Reprices the body's hex** (`sub_583730`, whose formula is literally
    ///    [`movepoints::mp_per_hex`]'s):
    ///    [`crate::logic::movepoints::CharacterMovement::mp_per_hex`] is recomputed in place from
    ///    the body's own dexterity and this level's [`Self::unit_inv`]. Nothing else on that
    ///    snapshot depends on gait, so nothing else is recomputed.
    /// 2. **Drops the move-range overlay cache** ([`Self::anchored_overlay`]), because the highlight
    ///    is `MP / mp_per_hex` hexes wide and that number just changed. The original's own overlay
    ///    is subscribed to the `0x15` event `sub_583730` fires for exactly this reason, so it
    ///    redraws the instant the button is clicked -- and so does this.
    /// 3. **Leaves an in-flight walk alone.** `sub_5AD870` snapshots the price into `UpdateMPDrv+12`
    ///    when the mover is built (`crate::logic::movement`'s own module doc), so a gait change
    ///    mid-route cannot reprice a route already under way in the original either. The change
    ///    takes effect on the NEXT route.
    ///
    /// **A gait change costs nothing** -- `sub_545F70` touches no MP at all, unlike the stance
    /// setter it sits next to (`sub_545FC0`, `mps_for_pose_change` = 7). Nothing here calls
    /// [`movepoints::spend_mp`].
    ///
    /// `None` when `index` is out of range. A body with no
    /// [`PopulationPlacement::movement`] snapshot (a vehicle, a trader) still gets its field
    /// written and its verdict reported -- there is simply no price to recompute for it.
    pub fn set_gait(
        &mut self,
        index: usize,
        requested: movepoints::Gait,
    ) -> Option<movepoints::GaitChange> {
        let unit_inv = self.unit_inv;
        let placement = self.try_body_mut(index)?;
        let change = movepoints::set_gait(placement.gait, requested, placement.can_run);
        placement.gait = change.gait;
        if !change.changed {
            // `sub_545F70`'s own `if (v4 && v3 != result)`: no event, so nothing downstream is
            // invalidated either. This early return is the whole reason `changed` is reported.
            return Some(change);
        }
        // `sub_583730` -- `stance` is now a live READ, not the `Stance::SimpleStand` literal
        // this line carried while the port had no stance field.
        let stance = placement.stance;
        if let (Some(unit_inv), Some(movement)) = (unit_inv, placement.movement.as_mut()) {
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, change.gait, &unit_inv);
        }
        self.invalidate_move_range();
        Some(change)
    }

    /// `sub_545FC0` (with its `sub_527F40` pre-check) applied to ONE placed body -- request a
    /// stance, get back what that body's stance actually became
    /// ([`movepoints::StanceChange`]), with `sub_514AF0`'s scuba veto
    /// ([`PopulationPlacement::can_crouch`]) already applied.
    ///
    /// A real change does five things beyond writing the field:
    ///
    /// 1. **Bills [`movepoints::StanceChange::cost`]** (`7` on the shipped data for a real
    ///    standing<->crouching flip, `0` for `Simple <-> Guard`) through the ONE deduction seam,
    ///    [`movepoints::spend_mp`] -- so it is combat-gated exactly like a walked hex, and clamped
    ///    at zero the same way. `sub_545FC0` calls `sub_518DF0` with `-mps_for_pose_change` and
    ///    nothing else.
    /// 2. **Reprices the body's hex** (`sub_583730`, the same call [`Self::set_gait`] makes):
    ///    crouching multiplies `mp_per_hex` by `hex_cost_crouch_factor` (`2.0`), FIRST, before the
    ///    run divide ([`movepoints::mp_per_hex`]'s own doc on why that order is coded literally).
    /// 3. **Recomputes [`PopulationPlacement::can_run`]** for the new stance, because its
    ///    clip-count term reads the CURRENT stance's own `Run` cell
    ///    ([`PopulationPlacement::run_clips_by_stance`]). A body that stands up into a stance whose
    ///    `Run` cell is blank is walked by the same veto `sub_520290` applies after an equipment
    ///    change -- so the gait is re-run through [`movepoints::set_gait`] here, which is exactly
    ///    what that function's refuse-by-substitution is for.
    /// 4. **Drops the move-range overlay cache**, because the highlight is `MP / mp_per_hex` hexes
    ///    wide and BOTH of those numbers just changed. The original's own overlay is subscribed to
    ///    `sub_583730`'s `0x15` event for exactly this reason.
    /// 5. **Hands the renderer the other stance block's clip pools** (`Body::stance_pools` ->
    ///    [`Self::pending_stance_pools`]) -- `sub_449800`, which is the WHOLE animation side of a
    ///    stance change: no transition clip exists, only a `0.5 s` cross-fade
    ///    (`crate::level::skin_pass::STANCE_BLEND_SECONDS`).
    ///
    /// **A route already under way is NOT repriced**, same as [`Self::set_gait`]: `sub_5AD870`
    /// snapshots the price into `UpdateMPDrv+12` when the mover is built, so neither the original
    /// nor this port reprices one. This port additionally does not change the moving body's SPEED
    /// mid-route, which the original WOULD (it derives speed from the clip that is playing,
    /// `sub_44E1C0`) -- that half is a port simplification, not a reproduced behaviour, and is
    /// written up as such in `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// **This is the STANCE AXIS ALONE, not a button.** The original never changes a stance without
    /// also writing a gait: all three of its posture buttons go through [`Self::switch_posture`],
    /// which runs `sub_527F40` in FRONT of both writes. [`Self::switch_posture`] is this method's
    /// only caller in the crate; this seam stays public because it is the one that isolates
    /// `sub_545FC0` for a test, and it carries its own copy of the same gate (through
    /// [`movepoints::set_stance`]) so that calling it directly cannot bill an unaffordable change.
    ///
    /// `None` when `index` is out of range, or when this level has no `unit_inv.txt` at all --
    /// without [`crate::logic::unit_inv::UnitInv::mps_for_pose_change`] there is no price to check
    /// against and no `sub_527F40` gate to run, so refusing outright is the honest answer rather
    /// than billing an invented `0`.
    pub fn set_stance(
        &mut self,
        index: usize,
        requested: movepoints::Stance,
    ) -> Option<movepoints::StanceChange> {
        let unit_inv = self.unit_inv?;
        let combat_mode = self.combat_mode;
        let placement = self.try_body_mut(index)?;
        let change = movepoints::set_stance(
            placement.stance,
            requested,
            // `None`, not `0`: a body this port keeps no balance for (a vehicle, a trader) has
            // nothing for `sub_527F40` to compare against, and the gate is skipped for it rather
            // than refusing it outright -- `movepoints::set_stance`'s own doc on why reading a
            // missing balance as zero made this asymmetric with `Self::set_gait`.
            placement.current_mp,
            placement.can_crouch(),
            &unit_inv,
        );
        if !change.changed {
            // `sub_545FC0`'s own `if (*(this+12) != v9)`: no `0x18` event, so nothing downstream is
            // invalidated, nothing is billed, and the renderer is not told anything either.
            return Some(change);
        }
        placement.stance = change.stance;
        if let Some(current_mp) = placement.current_mp.as_mut() {
            *current_mp = movepoints::spend_mp(*current_mp, change.cost, combat_mode);
        }
        // `sub_514A70` re-run for the new stance (point 3 above), then `sub_545F70` re-applied so a
        // body whose new stance has no `Run` clip is walked rather than left running into a blank
        // cell.
        placement.can_run = placement.can_run_in(change.stance);
        let gait = movepoints::set_gait(placement.gait, placement.gait, placement.can_run).gait;
        placement.gait = gait;
        let stance = change.stance;
        if let Some(movement) = placement.movement.as_mut() {
            // `sub_583730`, the same formula `Self::set_gait` re-runs -- crouch multiplies first.
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, gait, &unit_inv);
        }
        if let Some(pools) = self.body_pools(index) {
            let pools = pools.for_stance(stance).clone();
            self.pending_stance_pools.push((index, pools));
        }
        self.invalidate_move_range();
        // M11-fix: `classes/StanceChangeDrv.c`'s own class header -- `class StanceChangeDrv :
        // public DecoratorDrv, public EntityObserver, public MarkerObserver, public
        // SpectatorObserver`. Inheriting `SpectatorObserver` is what makes a stance change a
        // visibility EVENT in the original, and it has to be one here too now that the stance
        // really moves the eye (`Self::visible_targets`).
        //
        // There is no per-body visibility cache to invalidate -- `Self::visible_targets` answers
        // fresh on every call and `logic::vision`'s own module doc says the original keeps no fog
        // cache either. The one thing this scene DOES cache off visibility is `Self::combat_mode`
        // (`sub_5C3800`'s flag, recomputed from "does any player body see a hostile one"), so that
        // is what a crouch has to re-derive: dropping behind a wall can end combat mode, and
        // standing up can start it.
        self.refresh_combat_mode();
        Some(change)
    }

    /// The two lines every posture setter ends with: the cached move-range flood
    /// ([`Self::anchored_overlay`]) was computed against a per-hex price that just changed, so it is
    /// dropped and the overlay is marked for a rebuild. The original broadcasts `0x15`
    /// (`sub_583730`) and its own overlay is subscribed to it; this is that subscription.
    pub(in crate::level::scene) fn invalidate_move_range(&mut self) {
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
    }

    /// **Task D1, step 6 of `PoL::MovePersonAct::start` (`0x633810`)**: overwrite the mover's
    /// three movement parameters with the `3 * gait` row of `dword_70AAD8/70AADC/70AAE0`, keeping
    /// what was there so `update` (`0x633AB0`) can put it back.
    ///
    /// The row itself, and the bytes it was read out of, are in
    /// [`MoveGait::parameters`](crate::logic::pol::world::MoveGait::parameters); the third column
    /// never varies and is the constructor's own value, so there are two parameters here, not three.
    ///
    /// ⚠️ **This is NOT [`Self::set_stance`].** That method is the player's posture BUTTON:
    /// `sub_5731D0`/`sub_573240` gate it on `sub_561630` (7 movement points) and bill for it. The
    /// script reaches the setters `sub_545F70`/`sub_545FC0` DIRECTLY, with no gate and no bill —
    /// which is the same thing the missing `UpdateMPDrv` says about the walk itself
    /// ([`activity::MASK_MOVE_SCRIPT`]).
    ///
    /// `None` only for a body index that is not there.
    pub(in crate::level::scene) fn script_apply_gait(
        &mut self,
        body: usize,
        gait: crate::logic::pol::world::MoveGait,
    ) -> Option<crate::logic::pol::world::ScriptMove> {
        let placement = self.try_body(body)?;
        // `R4e`: номерок прогулки ≙ указатель `act+68` `[ДИЗ 0x633A11]`. См.
        // [`Self::script_move_tickets`].
        let ticket = self.next_script_move_ticket;
        let saved = crate::logic::pol::world::ScriptMove {
            body,
            ticket,
            saved_gait: placement.gait,
            saved_stance: placement.stance,
        };
        self.next_script_move_ticket += 1;
        self.script_move_tickets.insert(body, ticket);
        let (want_gait, want_stance) = gait.parameters();
        self.write_movement_parameters(body, want_gait, want_stance);
        Some(saved)
    }

    /// **Task D1**: the mirror of [`Self::script_apply_gait`], run from the act's `update` in the
    /// frame the walk stops.
    ///
    /// ⛔ **`R4e`: ходока, который выбыл из игры, здесь больше нет — и походку не получает никто.**
    /// `[ДИЗ 0x6336A0..0x6336DE]` слот 1 наблюдателя акта обнуляет `act+68` при коде 6, а
    /// `[ПСК 0x633AB0]` `update` восстанавливает три параметра только внутри
    /// `if (*(this+68) != 0)`. Номерок ([`Self::script_move_tickets`]) — то же условие, выраженное
    /// тем, что у порта есть вместо указателя: номер слота освобождается и достаётся новому телу
    /// `[ДИЗ 0x516EB7..0x516ECC]`, и без этой проверки скриптовая походка погибшего легла бы на
    /// нового жильца.
    pub(in crate::level::scene) fn script_restore_gait(
        &mut self,
        saved: crate::logic::pol::world::ScriptMove,
    ) {
        if self.script_move_tickets.get(&saved.body) != Some(&saved.ticket) {
            return;
        }
        self.script_move_tickets.remove(&saved.body);
        self.write_movement_parameters(saved.body, saved.saved_gait, saved.saved_stance);
    }

    /// The two raw setters, `sub_545F70` (gait, `GraphHuman+44`) and `sub_545FC0` (tactical stance,
    /// `+48`), plus the bookkeeping the port hangs off the `0x18`/`0x15` events they broadcast.
    ///
    /// `sub_545F70`'s own run VETO is applied (`if (!canRun) result = 2`), which is why a `run(...)`
    /// on a body that may not run walks: the veto substitutes a walk, it does not skip the write.
    /// The re-priced [`crate::logic::movepoints::mp_per_hex`], the crouch clip pool and the dropped
    /// move-range flood are the same three consequences [`Self::set_stance`] has — they follow from
    /// the field changing, not from who changed it.
    pub(in crate::level::scene) fn write_movement_parameters(
        &mut self,
        body: usize,
        gait: movepoints::Gait,
        stance: movepoints::Stance,
    ) {
        let unit_inv = self.unit_inv;
        let Some(placement) = self.try_body_mut(body) else {
            return;
        };
        let stance_changed = placement.stance != stance;
        placement.stance = stance;
        placement.can_run = placement.can_run_in(stance);
        placement.gait = movepoints::set_gait(placement.gait, gait, placement.can_run).gait;
        let gait = placement.gait;
        if let (Some(unit_inv), Some(movement)) = (unit_inv, placement.movement.as_mut()) {
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, gait, &unit_inv);
        }
        if !stance_changed {
            return;
        }
        if let Some(pools) = self.body_pools(body) {
            let pools = pools.for_stance(stance).clone();
            self.pending_stance_pools.push((body, pools));
        }
        self.invalidate_move_range();
        // A posture change is a visibility event (`StanceChangeDrv : … public SpectatorObserver`),
        // and the one thing this scene caches off visibility is combat mode — `Self::set_stance`'s
        // own closing note.
        self.refresh_combat_mode();
    }

    /// The body shared by all three posture BUTTONS (`Switch2Sit` `sub_573240`,
    /// `Switch2Run` `sub_5731D0`, `Switch2Stand` `sub_5732F0`), all three 112 bytes long and
    /// identical bar the two pushed immediates and the sense of the head branch. Disassembled from
    /// the shipped binary (not read out of Hex-Rays, which had this shape wrong for the port's
    /// first attempt -- recon note `0x573240`):
    ///
    /// ```text
    /// sub_573240 (Sit)                     sub_5731D0 (Run) / sub_5732F0 (Stand)
    ///   call sub_5164E0                      call sub_5164E0
    ///   cmp  [eax+0x30], 1                   cmp  [eax+0x30], 1
    ///   je   ret          ; already sitting  jne  skip_gate    ; already standing -> no gate
    ///   call sub_561630   ; the MP gate      call sub_561630
    ///   test al, al                          test al, al
    ///   je   ret          ; < 7 MP: NOTHING  je   ret          ; < 7 MP: NOTHING
    ///   call sub_56CBF0   ; the crew gate  skip_gate:
    ///   jne  ret                             call sub_56CBF0 / jne ret
    ///   call sub_545F70(gait)                call sub_545F70(gait)
    ///   call sub_545FC0(stance)              call sub_545FC0(stance)
    /// ```
    ///
    /// **The `je ret` after the MP gate jumps over BOTH field writes.** A body that cannot afford
    /// `mps_for_pose_change` does not get half the click applied: it keeps its stance AND its gait,
    /// so a running body refused the crouch keeps running. An earlier revision of this port called
    /// `set_stance` and `set_gait` unconditionally on the reading that `sub_5731D0` "makes both
    /// writes unconditionally and `sub_527F40` only ever greys the BUTTON out" -- both halves of
    /// that sentence are false (the gate is inside the handler, and code `3` is a message, not a
    /// greyed button: `movepoints::StanceRefusal::NotEnoughMovePoints`'s own doc). The visible
    /// symptom was a live `h_house` body with 3 MP being walked by a refused crouch, and a
    /// crouched body being put into the crouch+run combination this port's own docs call
    /// unreachable.
    ///
    /// **The gate is skipped when the button would not flip the tactical field**, which is what the
    /// `cmp [+0x30], 1` head test does: there is nothing to pay for, so `Switch2Run` on an already
    /// standing body sets the gait even at `0` MP. `Switch2Sit` differs in one detail -- its head
    /// test is an early `ret`, so pressing "sit" on an already crouching body writes NOTHING, not
    /// even the gait; the other two proceed to their writes.
    ///
    /// Within the writes, the stance half runs FIRST (the original's order is gait then stance) so
    /// that the gait half's own `can_run` veto is evaluated against the stance the body ends up in
    /// -- a body may have a `Run` clip standing and none crouched
    /// ([`PopulationPlacement::run_clips_by_stance`]). That reordering is a port choice and is
    /// recorded in `oracle/KNOWN_DIVERGENCES.md`; it cannot change an outcome the MP gate above
    /// already decided, because the gate now precedes both.
    ///
    /// The third gate, `sub_56CBF0`, is not modelled: it refuses the click for a body riding in a
    /// vehicle crew (`aiu_in_crew`, reason `6`) and this port has no crews at all
    ///
    /// `(None, None)` only when `index` is out of range or this level has no `unit_inv.txt`
    /// ([`Self::set_stance`]); a gated refusal reports both halves as unchanged, with the stance
    /// half carrying [`movepoints::StanceRefusal::NotEnoughMovePoints`].
    pub(in crate::level::scene) fn switch_posture(
        &mut self,
        index: usize,
        requested_stance: movepoints::Stance,
        requested_gait: movepoints::Gait,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        let Some(unit_inv) = self.unit_inv else {
            return (None, None);
        };
        let Some(placement) = self.try_body(index) else {
            return (None, None);
        };
        let stance = placement.stance;
        let gait = placement.gait;
        let unchanged = |refused| {
            (
                Some(movepoints::StanceChange {
                    stance,
                    changed: false,
                    cost: 0,
                    refused,
                }),
                Some(movepoints::GaitChange {
                    gait,
                    changed: false,
                    vetoed: false,
                }),
            )
        };
        if stance.is_crouching() == requested_stance.is_crouching() {
            // `cmp [+0x30], 1` did not take the branch that leads to the gate. For `Switch2Sit`
            // (`requested_stance` crouching) that is the `je ret` -- the whole handler returns.
            if requested_stance.is_crouching() {
                return unchanged(None);
            }
            // For `Switch2Run`/`Switch2Stand` it is `jne skip_gate`: no flip, nothing to pay,
            // straight to the writes.
        } else {
            // `call sub_561630 / test al, al / je ret` -- `sub_527F40` compares the RAW balance
            // against `mps_for_pose_change`, not against what this particular flip costs, and a
            // failure returns before either `sub_545F70` or `sub_545FC0` is reached.
            let price = unit_inv.mps_for_pose_change;
            if placement.current_mp.is_some_and(|mp| mp < price) {
                return unchanged(Some(movepoints::StanceRefusal::NotEnoughMovePoints));
            }
        }
        let stance = self.set_stance(index, requested_stance);
        let gait = self.set_gait(index, requested_gait);
        (stance, gait)
    }

    /// `Switch2Run` (`sub_5731D0`) -- gait `1` AND stance `2`, the two field writes that
    /// button makes, behind the MP gate they share ([`Self::switch_posture`]). Returns both halves'
    /// verdicts.
    pub fn switch_to_run(
        &mut self,
        index: usize,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        self.switch_posture(
            index,
            movepoints::Stance::SimpleStand,
            movepoints::Gait::Run,
        )
    }

    /// `Switch2Sit` (`sub_573240`) -- gait `2` AND stance `1`. **Sitting down forces a walk**,
    /// which is why the crouch+run combination is unreachable from the original's UI at all (recon
    /// note `0x527930`) and is unreachable here. The MP gate covers both writes
    /// ([`Self::switch_posture`]).
    pub fn switch_to_sit(
        &mut self,
        index: usize,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        self.switch_posture(index, movepoints::Stance::Crouch, movepoints::Gait::Walk)
    }

    /// `Switch2Stand` (`sub_5732F0`) -- gait `2` AND stance `2`, i.e. the "neither button
    /// pressed" state of the original's two mutually exclusive toggles, behind the same MP gate
    /// ([`Self::switch_posture`]).
    pub fn switch_to_stand(
        &mut self,
        index: usize,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        self.switch_posture(
            index,
            movepoints::Stance::SimpleStand,
            movepoints::Gait::Walk,
        )
    }

    /// The `game.button.sit` toggle on the SELECTED body -- what the `KeyC` binding runs
    /// ([`GpuScene::on_event`]). A standing body sits ([`Self::switch_to_sit`]), a crouching one
    /// stands back up ([`Self::switch_to_stand`]), exactly like the original's two-state button.
    ///
    /// `None` when nothing is selected.
    pub fn toggle_selected_stance(
        &mut self,
    ) -> Option<(
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    )> {
        // P1-17: `Switch2Sit`/`Switch2Stand` are read inside `sub_56A420`, which an activity in
        // flight skips whole -- [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        let crouching = self.try_body(index)?.stance.is_crouching();
        Some(if crouching {
            self.switch_to_stand(index)
        } else {
            self.switch_to_sit(index)
        })
    }

    /// M8 block 4, part C: `W` (DIK `0x11`, `byte_70DB99`) — stand up UNCONDITIONALLY.
    ///
    /// `sub_56A420` reads it as a key of its own, beside the two toggles: `S` flips crouch and `R`
    /// flips run, but `W` only ever calls `Switch2Stand`. This port had no such entry point at all
    /// — both of its posture keys were toggles.
    pub fn stand_selected_up(&mut self) -> Option<()> {
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        self.switch_to_stand(index);
        Some(())
    }

    /// The `game.button.run` toggle on the SELECTED body -- what the `KeyB` binding runs
    /// (see [`GpuScene::on_event`]). A walking body is put into [`Self::switch_to_run`] (gait `1`,
    /// stance `2`), a running one back into [`Self::switch_to_stand`] (gait `2`, stance `2`), which
    /// is exactly the pressed/unpressed pair of the original's own two-state button.
    ///
    /// **Completed in M5.9.** Through M5.8 this wrote the gait alone, because no live stance field
    /// existed to force -- so pressing "run" while crouched left the body crouching, which the
    /// original's `sub_5731D0` never does. Both halves are written now, so the two toggles
    /// (`KeyB` here, `KeyC` -> [`Self::toggle_selected_stance`]) are mutually exclusive the way the
    /// original's two buttons are.
    ///
    /// The original has no HOTKEY for either (recon note `0x545F70`: nothing in
    /// `Scripts/Interface/*.txt` binds one; they are buttons in the bottom panel), so the keys
    /// themselves are this port's addition -- recorded in `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// Returns the GAIT half's verdict, the one `KeyB`'s own diagnostic prints; the stance half is
    /// reachable through [`Self::switch_to_run`]/[`Self::switch_to_stand`] for a caller that wants
    /// both. `None` when nothing is selected.
    pub fn toggle_selected_gait(&mut self) -> Option<movepoints::GaitChange> {
        // P1-17: `Switch2Run`/`Switch2Stand` live in the same skipped `sub_56A420` block --
        // [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        let running = self.try_body(index)?.gait == movepoints::Gait::Run;
        let (_, gait) = if running {
            self.switch_to_stand(index)
        } else {
            self.switch_to_run(index)
        };
        gait
    }

    /// M11-fix (audit F4): the SELECTED body's fire mode, advanced one step -- what the `KeyM`
    /// binding runs ([`GpuScene::on_event`]).
    ///
    /// The original switches modes with three interface buttons,
    /// `GameFormDetail::WeaponSelector`'s `Switch2Aimshot`/`Switch2Snapshot`/`Switch2Autoshot`, and
    /// keeps the chosen one on the shooting entity (`sub_516640` reads it back for `sub_537FF0`'s
    /// `mode == 2` branch). **This port has no interface at all**, so the KEY is this port's own
    /// addition, on exactly the same standing as `KeyB` (gait) and `KeyC` (stance) already are --
    /// see [`Self::toggle_selected_gait`]'s own doc and `oracle/KNOWN_DIVERGENCES.md`. A three-state
    /// cycle on one key, rather than three keys, because the original's three buttons are mutually
    /// exclusive and nothing here needs to reach a given mode in one press.
    ///
    /// **A weapon with no burst is skipped, not offered and refused.**
    /// [`crate::logic::shot::burst_available`] answers `false` for
    /// [`accuracy::FireMode::Autoshot`] when `qty_in_auto_shot <= 1` (21 of the 49 shipped
    /// weapons), which is the button's own gate (`sub_53BBB0`); cycling into a mode the body
    /// cannot be PUT into would leave it unable to shoot at all.
    ///
    /// Returns the mode the body ended up on, or `None` when nothing is selected. A body holding no
    /// weapon still cycles -- the mode is the BODY's state in the original too, not the weapon's --
    /// but it can only reach the two modes every weapon has.
    pub fn toggle_selected_fire_mode(&mut self) -> Option<(usize, accuracy::FireMode)> {
        // P1-17: `GameFormDetail::WeaponSelector` is polled from the skipped `sub_56A420` block --
        // [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        let placement = self.try_body(index)?;
        let burst_available = Self::body_weapon(placement, &self.item_tables)
            .is_some_and(|(weapon, _ammo)| shot::burst_available(weapon));
        let next = match placement.fire_mode {
            accuracy::FireMode::Aimed => accuracy::FireMode::Snapshot,
            accuracy::FireMode::Snapshot if burst_available => accuracy::FireMode::Autoshot,
            accuracy::FireMode::Snapshot | accuracy::FireMode::Autoshot => {
                accuracy::FireMode::Aimed
            }
        };
        self.try_body_mut(index)?.fire_mode = next;
        Some((index, next))
    }
}
