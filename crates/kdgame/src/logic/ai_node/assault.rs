//! Узел штурма (`AssaultNode`): состояния, преследование и тик.

use super::*;

// AssaultEnemyNode -- a DIFFERENT class with a DIFFERENT dispatcher

/// M11: the nine states of `AssaultEnemyNode` (`sub_5A4560`, vtable `0x69688C` slot 2).
///
/// PROVED BY DISASSEMBLER. The dispatcher is not a `switch` at all -- it indexes two parallel
/// arrays, `dword_711140[2*state]` (the handler) and `dword_711144[2*state]` (a multiple-inheritance
/// thunk offset added to `this`), and the whole table is written by one initialiser, `sub_67D130`:
///
/// ```asm
/// 0x0067d130  mov dword ptr [0x711140], 0x5a6650   ; 0 thinkFixed
/// 0x0067d144  mov dword ptr [0x711148], 0x5a6ac0   ; 1 thinkLookRound
/// 0x0067d158  mov dword ptr [0x711150], 0x5a5b10   ; 2 thinkAttack
/// 0x0067d16c  mov dword ptr [0x711158], 0x5a7480   ; 3 thinkWeaponSearch
/// 0x0067d180  mov dword ptr [0x711160], 0x5a7860   ; 4 thinkWeaponTake
/// 0x0067d194  mov dword ptr [0x711168], 0x5a6f70   ; 5 thinkPursuit
/// 0x0067d1a8  mov dword ptr [0x711170], 0x561140   ; 6 (parked)
/// 0x0067d1bc  mov dword ptr [0x711178], 0x5a6f40   ; 7 (wait, then back to 0)
/// 0x0067d1d0  mov dword ptr [0x711180], 0x5a7430   ; 8 (interrupt cleanup)
/// 0x0067d1e4  ret
/// ```
///
/// Every odd slot (`0x711144`, `0x71114c`, ...) is written `0`, and the `ret` right after slot `8`
/// is what proves the table has EXACTLY nine entries. Two consequences the port must not lose:
///
/// * **Nine states, not six.** `FixedEnemyNode` has six plus an inline case `7`.
/// * **The numbers do not line up between the two classes.** Assault's `3` is `thinkWeaponSearch`;
///   Fixed's `3` is `thinkReturn2Base`. Reusing a bare integer across the two would fuse a weapon
///   hunt with a walk home.
///
/// ⚠️ This CORRECTS the project's own note on `0x59CCE0`, which listed `sub_5A5000`, `sub_5A5230`
/// and `sub_5A4980` as states. They are in no slot of the table: `callers sub_5A5000` and
/// `callers sub_5A5230` are exactly `sub_5A6650, sub_5A6AC0` (they are the two pursuit triggers,
/// called FROM those handlers) and `callers sub_5A4980` is `sub_5A7480, sub_5A7860`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssaultState {
    /// `0` `sub_5A6650` -- `thinkFixed`. The "standing" state, which nevertheless walks.
    Fixed,
    /// `1` `sub_5A6AC0` -- `thinkLookRound`.
    LookRound,
    /// `2` `sub_5A5B10` -- `thinkAttack`.
    Attack,
    /// `3` `sub_5A7480` -- `thinkWeaponSearch`. **Body not read** -- see [`AssaultNode::tick`].
    WeaponSearch,
    /// `4` `sub_5A7860` -- `thinkWeaponTake`. **Body not read** -- see [`AssaultNode::tick`].
    WeaponTake,
    /// `5` `sub_5A6F70` -- `thinkPursuit`. **`FixedEnemyNode` has no such state at all.**
    Pursuit,
    /// `6` `sub_561140` -- the node is SWITCHED OFF. Not a stub in the port's sense: the handler is
    /// `xor al, al; ret 4` (PROVED BY DISASSEMBLER, `0x561140`, five bytes), i.e. it does nothing
    /// and never leaves.
    ///
    /// It is reached only from outside, through vtable slot 8 (`sub_5A4B90`: `*(this+10) = 6`), and
    /// slot 7 (`sub_59CE60`: `return *(this+10) == 6 && *(this+4) == 0`) asks whether a node is
    /// stopped AND idle. Both slots are SHARED with `FixedEnemyNode`, so this is not an assault-only
    /// state -- see [`State::Stopped`], [`AssaultNode::stop`] and [`LeafNode::stop`].
    ///
    /// ⚠️ The first recon pass called this dead code; `docs/audit/recon-assault-node-round2.md` §3
    /// found the two vtable slots and refuted that. It is "the node has finished", not an error.
    Stopped,
    /// `7` `sub_5A6F40` -- wait for the queued walk, then back to [`Self::Fixed`].
    ///
    /// PROVED BY DISASSEMBLER (`0x5A6F40`, 36 bytes, read whole):
    ///
    /// ```asm
    /// 0x005a6f49  lea  eax, [esi + 0x48]      ; +72 -- the remembered enemy cell
    /// 0x005a6f4d  call 0x5b8230
    /// 0x005a6f52  test al, al
    /// 0x005a6f54  jne  0x5a6f5d
    /// 0x005a6f56  mov  dword ptr [esi + 0x28], 0   ; state = 0 (thinkFixed)
    /// 0x005a6f5d  xor  al, al                      ; always returns false
    /// ```
    ///
    /// Fixed's equivalent branch sends the node to its state `3` (`thinkReturn2Base`); assault's
    /// sends it to `0`, because **assault has no return-to-post state to send it to**.
    WaitMove,
    /// `8` `sub_5A7430` -- interrupt cleanup.
    ///
    /// PROVED BY DISASSEMBLER (`0x5A7430`, 67 bytes, read whole):
    ///
    /// ```asm
    /// 0x005a7430  mov  eax, [ecx + 0x24]           ; the interrupt code
    /// 0x005a7433  mov  dword ptr [ecx + 0x28], 0   ; STATE = 0 -- unconditional, before anything
    /// 0x005a743a  test eax, eax
    /// 0x005a743c  jne  0x5a7462                    ; code 0: pop the head of the list at +0x78
    /// 0x005a745d  mov  al, 1                       ; ...and RE-DISPATCH
    /// 0x005a7462  cmp  eax, 7
    /// 0x005a7465  jne  0x5a745d                    ; any other code: re-dispatch too
    /// 0x005a7467  mov  dword ptr [ecx + 0xc], 3    ; code 7: phase = spent...
    /// 0x005a746e  xor  al, al                      ; ...and stop
    /// ```
    ///
    /// ⚠️ The Hex-Rays reading quoted in `docs/audit/recon-assault-node.md` §1 **drops the
    /// unconditional `state = 0`** and shows only the phase write. The instruction stream has it
    /// first, before the branch, so this state always lands the node back in `thinkFixed`.
    Interrupted,
}

impl AssaultState {
    /// The table index the original dispatches on. `AssaultEnemyNode` and `FixedEnemyNode` do NOT
    /// share these numbers -- see the enum's own doc.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Fixed => 0,
            Self::LookRound => 1,
            Self::Attack => 2,
            Self::WeaponSearch => 3,
            Self::WeaponTake => 4,
            Self::Pursuit => 5,
            Self::Stopped => 6,
            Self::WaitMove => 7,
            Self::Interrupted => 8,
        }
    }

    /// The handler's address in `kdgame.exe`, straight off `sub_67D130`'s table.
    #[must_use]
    pub const fn handler_va(self) -> u32 {
        match self {
            Self::Fixed => 0x005A_6650,
            Self::LookRound => 0x005A_6AC0,
            Self::Attack => 0x005A_5B10,
            Self::WeaponSearch => 0x005A_7480,
            Self::WeaponTake => 0x005A_7860,
            Self::Pursuit => 0x005A_6F70,
            Self::Stopped => 0x0056_1140,
            Self::WaitMove => 0x005A_6F40,
            Self::Interrupted => 0x005A_7430,
        }
    }

    /// The name the engine prints for this state (`|A|<name>:` lines), or `None` for the four the
    /// engine never names.
    #[must_use]
    pub const fn printed_name(self) -> Option<&'static str> {
        match self {
            Self::Fixed => Some("thinkFixed"),
            Self::LookRound => Some("thinkLookRound"),
            Self::Attack => Some("thinkAttack"),
            Self::WeaponSearch => Some("thinkWeaponSearch"),
            Self::WeaponTake => Some("thinkWeaponTake"),
            Self::Pursuit => Some("thinkPursuit"),
            Self::Stopped | Self::WaitMove | Self::Interrupted => None,
        }
    }
}

/// M11: which of the two triggers put an assault body into [`AssaultState::Pursuit`].
///
/// They are separate functions with separate flags, separate radii and separate log lines, and
/// `FixedEnemyNode` has neither. Both are checked -- in this order -- by `thinkFixed` AND
/// `thinkLookRound`, before either of them does anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PursuitTrigger {
    /// `sub_5A5230`, flag `+68`: "|A|thinkLookRound: в меня стреляли - будем преследовать"
    /// (`0x696934`). Chases the SHOOTER's cell, scattered over a radius of `3`.
    ShotAt,
    /// `sub_5A5000`, flag `+48`: "|A|thinkLookRound: мне сообщили о враге" (`0x69696C`). Chases the
    /// REPORTED enemy's cell, scattered over a radius of `1`.
    Reported,
}

/// хвост: радиус рассыпки клетки погони — второй аргумент
/// `sub_5B47D0` на месте триггера.
///
/// Read off the two bodies, not guessed: `sub_5A5230` builds its candidate disc with
/// `sub_5B47D0(this + 60, 3, ...)` and `sub_5A5000` with `sub_5B47D0(this + 13, 1, ...)` —
/// a `[СЕГ]` reading of both, whose tails then reduce the disc to REACHABLE cells
/// (`sub_5B54F0(..., 1)` against the body's own pass field, filled by the preceding
/// `sub_55C270(graph, 0, 0, 0)`) and draw ONE uniformly random survivor
/// (`sub_5B54A0` -> `sub_510C20(count)`). `sub_5B54A0` on an EMPTY set answers `{0, 0}`;
/// this port answers with the trigger cell itself instead (the radius zero it shipped with
/// before this tail) — a documented divergence, not a guess.
pub const PURSUIT_SCATTER_SHOT_AT: i32 = 3;

/// See [`PURSUIT_SCATTER_SHOT_AT`] — the "мне сообщили" disc of `sub_5A5000`.
pub const PURSUIT_SCATTER_REPORTED: i32 = 1;

/// M11: one leaf of the behaviour tree for an `assault`/`assaulttech` body.
///
/// This is a SECOND class, not a mode of [`LeafNode`]. The weight is the reason it exists: measured
/// on the shipped corpus, `assault` is 125 of the 787 placements across all 31 maps (16%), 3.3x as
/// many as `fixed` (38) -- so until now the most common combat behaviour in the game was being
/// played by the wrong state machine.
///
/// # What is different from `FixedEnemyNode`, and what proves it
///
/// | difference | proof |
/// |---|---|
/// | nine states, not six | `sub_67D130`, disassembled -- [`AssaultState`] |
/// | **no return-to-post state exists** | the table has no such handler; every give-up path ends on the spot or in `thinkFixed` |
/// | **`thinkAttack` with no target CHASES** instead of walking home | `sub_5A5B10`: `*(this+72) = *(this+84); *(this+76) = *(this+88); *(this+40) = 5` |
/// | two pursuit triggers Fixed does not have | `sub_5A5230` / `sub_5A5000`, both ending `*(this+40) = 5` |
/// | `thinkPursuit` is a real state | `sub_5A6F70`, 1205 bytes |
/// | it sweeps a turn EARLIER | `[0x697c40] = 2` against Fixed's `[0x697c28] = 3` |
///
/// # Evidence level
///
/// The dispatcher table, the two retry thresholds, the `5.0` and `22.0` radii, states `6`, `7` and
/// `8` and the shot-at writer are DISASSEMBLER-grade (addresses quoted at each site). The bodies of
/// states `0`, `1`, `2` and `5` were read from Hex-Rays pseudocode in full, and their state and
/// phase writes were spot-checked against the instruction stream; their float constants were not
/// all re-read, so nothing here carries one that was not disassembled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssaultNode {
    pub(super) state: AssaultState,
    pub(super) phase: TurnPhase,
    /// `+44`, the idle counter of `thinkFixed`. NOT the same field as [`LeafNode`]'s `+56`.
    pub(super) retries: u32,
    /// `+20`, the sweep leg of `thinkLookRound`.
    pub(super) look_step: u32,
    /// `+72/+76` -- the cell this body is chasing. Survives across turns, like the patrol point.
    pub(super) remembered_enemy: Option<usize>,
    /// `+84/+88` -- where the target stood the last time `thinkAttack` saw one. `thinkAttack` copies
    /// it into `+72/+76` the moment the target is gone, which is the chase this class has instead of
    /// a walk home.
    pub(super) last_enemy_seen: Option<usize>,
    /// Which trigger last fired, for the caller's log line and for tests.
    pub(super) last_trigger: Option<PursuitTrigger>,
    /// The ignore list -- `AssaultEnemyNode`'s set at `+120` (`this+30` dword). The same
    /// life as [`LeafNode`]'s: interrupt `1` adds to it, `4`/`5` and a fresh retake clear it, and
    /// state `8` (`Interrupted`, `sub_5A7430`) pops its FRONT on the way back to `thinkFixed`.
    pub(super) ignored_targets: [usize; IGNORED_TARGETS_CAP],
    pub(super) ignored_len: usize,
}

impl Default for AssaultNode {
    fn default() -> Self {
        Self::new()
    }
}

impl AssaultNode {
    /// A node parked in [`AssaultState::Fixed`], which is state `0`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: AssaultState::Fixed,
            phase: TurnPhase::Clear,
            retries: 0,
            look_step: 0,
            remembered_enemy: None,
            last_enemy_seen: None,
            last_trigger: None,
            ignored_targets: [0; IGNORED_TARGETS_CAP],
            ignored_len: 0,
        }
    }

    #[must_use]
    pub fn state(&self) -> AssaultState {
        self.state
    }

    #[must_use]
    pub fn phase(&self) -> TurnPhase {
        self.phase
    }

    #[must_use]
    pub fn retries(&self) -> u32 {
        self.retries
    }

    #[must_use]
    pub fn look_step(&self) -> u32 {
        self.look_step
    }

    /// The cell this body is chasing -- the original's `+72/+76`.
    #[must_use]
    pub fn remembered_enemy(&self) -> Option<usize> {
        self.remembered_enemy
    }

    /// Which of the two triggers last sent this node into [`AssaultState::Pursuit`].
    #[must_use]
    pub fn last_trigger(&self) -> Option<PursuitTrigger> {
        self.last_trigger
    }

    /// Place the node in a given state. For tests and for a caller restoring a saved node.
    pub fn set_state(&mut self, state: AssaultState) {
        self.state = state;
    }

    /// `sub_5A4B90` -- vtable slot 8, "switch this node off": `state = 6`, then ask slot 7.
    ///
    /// The SAME function as [`LeafNode::stop`] in the shipped binary -- slot 8 of both vtables holds
    /// `0x5A4B90` -- which is why the two classes have the same pair of methods rather than an
    /// assault-only one. See [`AssaultState::Stopped`].
    pub fn stop(&mut self) {
        self.state = AssaultState::Stopped;
    }

    /// `sub_59CE60` -- vtable slot 7, "is this node switched off?": `state == 6 && *(this+4) == 0`.
    ///
    /// The second term is the node's current-activity slot; see [`LeafNode::is_stopped`] for why it
    /// is a parameter.
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == AssaultState::Stopped && !action_busy
    }

    /// `sub_5B8750(this, NULL)` — тик БЕЗ указателя `done`:
    /// пре-гейт пишет в фазу начало ([`TurnPhase::Clear`], `0`) и выходит, автомат не
    /// запускается. Так `sub_5969D0` обслуживает НЕкурсорных детей каждый кадр.
    pub fn tick_null(&mut self) {
        self.phase = TurnPhase::Clear;
    }

    /// Store the cell to chase -- what `sub_5A5230`/`sub_5A5000` write into `+72/+76` after they
    /// pick a cell near the shooter, and what `thinkPursuit` walks to.
    pub fn set_remembered_enemy(&mut self, cell: Option<usize>) {
        self.remembered_enemy = cell;
    }

    /// The ignore list -- the original's set at `+120`. Same life as [`LeafNode`]'s.
    #[must_use]
    pub fn ignored_targets(&self) -> &[usize] {
        &self.ignored_targets[..self.ignored_len]
    }

    /// Put a target into the ignore list (interrupt code `1`, `sub_576700`).
    pub fn push_ignored(&mut self, target: usize) {
        let live = &self.ignored_targets[..self.ignored_len];
        if !live.contains(&target) && self.ignored_len < IGNORED_TARGETS_CAP {
            self.ignored_targets[self.ignored_len] = target;
            self.ignored_len += 1;
        }
    }

    /// Clear the list -- `sub_473D30(this+24)` on the codes `4`/`5` and on a fresh retake.
    pub fn clear_ignored(&mut self) {
        self.ignored_len = 0;
    }

    /// Снять ПЕРВЫЙ элемент списка -- `sub_5A7430`'s код-0 ветка
    /// (`0x5a743c`..`0x5a745d`: pop головы набора `+120`, затем re-dispatch). У движка это
    /// `std::set` и «голова» — наименьший ключ; у порта список в порядке добавления, и
    /// голова — раньше всех добавленный. Возвращает снятого; `None` — список пуст.
    pub fn pop_ignored_front(&mut self) -> Option<usize> {
        if self.ignored_len == 0 {
            return None;
        }
        let front = self.ignored_targets[0];
        self.ignored_targets.copy_within(1..self.ignored_len, 0);
        self.ignored_len -= 1;
        Some(front)
    }

    /// The two pursuit triggers, in the engine's own order: `sub_5A5230` first, then `sub_5A5000`.
    ///
    /// Both bodies end identically -- `sub_5AD6D0(this+32, 7); *(this+40) = 5; *(this+12) = 2;
    /// return 1` -- so the only thing that differs between them is which flag opened the door and
    /// which cell is chased. Verified on the tail of `sub_5A5230`:
    ///
    /// ```text
    /// *(_DWORD *)(this + 40) = 5;   // state = 5, thinkPursuit
    /// *(_DWORD *)(this + 12) = 2;   // phase = 2, the turn goes on
    /// return 1;
    /// ```
    ///
    /// ⚠️ What the NODE does not do itself: the original does not chase the trigger's cell
    /// directly. It builds a disc of candidate cells around the stored trigger cell
    /// ([`candidate_disc`], radius [`PURSUIT_SCATTER_SHOT_AT`] for the shot-at trigger and
    /// [`PURSUIT_SCATTER_REPORTED`] for the report), filters them ([`keep_reachable`]) and picks a
    /// UNIFORMLY RANDOM one (`sub_5B54A0`). That draw needs the body's pass field, so it lives in
    /// the world seam [`crate::logic::ai_turn::AiWorld::take_pursuit_trigger`]
    /// ([`crate::level::scene_ai::GameScene::ai_scatter_pursuit_cell`]) — the node only names WHICH
    /// flag is being consumed.
    pub(super) fn pursuit_trigger(&mut self, inputs: &Inputs) -> Option<PursuitTrigger> {
        if inputs.shot_at {
            Some(PursuitTrigger::ShotAt)
        } else if inputs.enemy_reported {
            Some(PursuitTrigger::Reported)
        } else {
            None
        }
    }

    pub(super) fn enter_pursuit(&mut self, trigger: PursuitTrigger) {
        self.last_trigger = Some(trigger);
        self.state = AssaultState::Pursuit;
        self.phase = TurnPhase::Working;
    }

    /// `thinkFixed` (`sub_5A6650`, state `0`) -- read in full.
    ///
    /// The order below is the engine's, and the fall-through in the middle is the engine's too:
    ///
    /// ```text
    /// no assault weapon AND no grenade -> "надо искать пушку!"  state = 3, phase = 2, retries = 0
    /// enemy found -> "я увидел врага!", alert allies within 22.0, retries = 0, sub_5A5730:
    ///     sub_5A5730 sets state = 2 / phase = 2 AT ITS TOP, then returns 1 only if it queued a
    ///     repositioning walk. On 0 the handler FALLS THROUGH to LABEL_7 in the same frame.
    /// LABEL_7:
    ///     sub_5A5230 ("в меня стреляли")   -> state = 5, retries = 0
    ///     sub_5A5000 ("сообщили о враге")  -> state = 5, retries = 0
    ///     a remembered enemy cell with a route -> queue the walk, state = 7, phase = 2
    ///     ++retries >= [0x697c40] (=2) -> "пора оборачиваться": state = 1, look_step = 0,
    ///                                     retries = 0, phase = 2, first sweep leg queued
    ///     otherwise -> "еще не время обернуться": phase = 3 and NOTHING else
    /// ```
    ///
    /// The fall-through is PROVED BY DISASSEMBLER, not read off pseudocode -- it is odd enough to
    /// be worth the check:
    ///
    /// ```asm
    /// 0x005a67fc  mov  dword ptr [esi + 0x2c], 0   ; retries = 0, BEFORE the call
    /// 0x005a6803  call 0x5a5730
    /// 0x005a6808  test al, al
    /// 0x005a680a  jne  0x5a6a7a                    ; queued a walk -> done for this frame
    /// 0x005a6810  ...                              ; otherwise straight on into the ignore-list
    /// 0x005a6828  call 0x5a5230                    ; ...the two triggers...
    /// 0x005a683f  call 0x5a5000
    /// 0x005a6931  inc  dword ptr [esi + 0x2c]      ; ...and the idle counter, target or no target
    /// ```
    ///
    /// So a body that spots somebody while standing on a cell it does not need to leave sets state
    /// `2` and then keeps thinking: it can end the same frame chasing a shooter instead, and it
    /// spends the rest of the turn (`phase = 3`) rather than shooting on the spot. Reproduced as
    /// written -- the mandate is to reproduce the engine's mistakes too.
    pub(super) fn tick_fixed(&mut self, inputs: &Inputs) -> bool {
        // The engine's test is "no weapon passing `AssaultWeaponComparator` AND no grenade": a
        // grenade alone counts as armed. A tech node has no weapon-search state to go to at all --
        // see [`Inputs::tech`].
        if !inputs.has_usable_weapon && !inputs.tech {
            self.state = AssaultState::WeaponSearch;
            self.phase = TurnPhase::Working;
            self.retries = 0;
            return false;
        }
        if inputs.target_found {
            self.retries = 0;
            // `sub_5A5730`'s own first two instructions, before any comparator runs.
            self.state = AssaultState::Attack;
            self.phase = TurnPhase::Working;
            if inputs.repositioning {
                return false;
            }
            // ...and otherwise the engine keeps going into the triggers below. Left in on purpose:
            // it is why a body that spots somebody while being shot at ends the frame chasing the
            // SHOOTER rather than attacking what it saw.
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.retries = 0;
            self.enter_pursuit(trigger);
            return false;
        }
        if inputs.remembered_enemy_position && inputs.route_available {
            self.state = AssaultState::WaitMove;
            self.phase = TurnPhase::Working;
            return false;
        }
        self.retries += 1;
        if self.retries >= ASSAULT_RETRY_LIMIT {
            self.retries = 0;
            self.look_step = 0;
            self.state = AssaultState::LookRound;
            self.phase = TurnPhase::Working;
        } else {
            self.phase = TurnPhase::Spent;
        }
        false
    }

    /// `thinkLookRound` (`sub_5A6AC0`, state `1`) -- read in full.
    ///
    /// Structurally the same three-leg sweep as `FixedEnemyNode`'s, with ONE difference that shows
    /// on screen: the two pursuit triggers are consulted before the sweep is, so an assault body
    /// that is shot at mid-sweep abandons the sweep and goes hunting, where a fixed body finishes
    /// turning around.
    ///
    /// The engine's guard is a single conjunction -- `ignore-list check && sub_5A5230(this) == 0 &&
    /// sub_5A5000(this) == 0` -- so the sweep runs only when BOTH triggers are silent.
    ///
    /// ⚠️ Unlike `thinkFixed`, this handler does NOT reset the idle counter on either trigger; only
    /// `thinkFixed` writes `*(this+44) = 0` there. Reproduced as written.
    ///
    /// ⚠️ Not reproduced, and shared with [`LeafNode::tick_look_round`]: the engine advances the leg
    /// only once the body is actually facing the leg's angle (`fabs(*(this+80) - facing) <
    /// [0x7088D0]`, `0.10471975` = 6 degrees), and re-queues the rotation otherwise. This port's
    /// [`super::ai_turn::AiSide`] queues one leg per tick and reads the counter directly, which is
    /// the divergence `LeafNode` already carries.
    pub(super) fn tick_look_round(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            self.state = AssaultState::Attack;
            self.phase = TurnPhase::Working;
            if inputs.repositioning {
                return false;
            }
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.enter_pursuit(trigger);
            return false;
        }
        if self.look_step >= LOOK_STEPS {
            // "полностью закончил разворот": `*(this+40) = 0`, `*(this+12) = 3`. State ZERO -- there
            // is no return-to-post to go to.
            self.state = AssaultState::Fixed;
            self.look_step = 0;
            self.phase = TurnPhase::Spent;
        } else {
            self.look_step += 1;
            self.phase = TurnPhase::Working;
        }
        false
    }

    /// `thinkAttack` (`sub_5A5B10`, state `2`) -- read in full, 2869 bytes.
    ///
    /// Three things here have no counterpart in `FixedEnemyNode`'s `thinkAttack` (`sub_59CEB0`):
    ///
    /// 1. **No target left -> a CHASE, not a walk home.** The engine's own tail:
    ///    ```text
    ///    *(_DWORD *)(this + 72) = *(_DWORD *)(this + 84);   // remembered cell = last seen cell
    ///    *(_DWORD *)(this + 76) = *(_DWORD *)(this + 88);
    ///    *(_DWORD *)(this + 40) = 5;                        // state = thinkPursuit
    ///    *(_DWORD *)(this + 12) = 2;                        // the turn goes ON
    ///    *(_DWORD *)(this + 36) = 0;
    ///    ```
    ///    Fixed prints "врагов нет - на базу" and goes to its state `3`. Assault has no such state.
    /// 2. **Interrupt `1` ("нет линии офня") walks toward the target** -- "|A|thinkAttack: подойдем
    ///    поближе" (`0x696C18`): it builds a pass field, picks a reachable enemy's cell (or, if
    ///    none is reachable, a random cell within radius `6` of itself) and queues a move. Fixed's
    ///    code-`1` branch has no routing call at all.
    /// 3. The weapon test is "no assault weapon AND no grenade", so a body holding only grenades is
    ///    armed here.
    ///
    /// Аудит §2.2: the half-route IS reproduced now --
    /// [`Self::half_route`] (=`sub_530FD0`) inside [`super::ai_turn::AiWorld::approach`], the one
    /// caller of this branch. The engine erases the TARGET-side half of the stored route (its
    /// vectors are target-first), so the body walks the near `ceil(n/2)` cells and stops at the
    /// route's midpoint.
    ///
    /// ⚠️ NOT reproduced, deliberately: the health-driven weapon switch. The second recon pass
    /// settled the reading this note used to hedge on -- PROVED BY DISASSEMBLER,
    /// `0x5A627F..0x5A6297`: `call 0x510BE0` / `fstp [ebp-0x18]` / `movss xmm0, [0x683710]` (the four
    /// bytes there are `9a 99 19 3f` = `0.60000002`) / `comiss xmm0, [ebp-0x18]` / `jbe`, so
    /// **`0.6 <= health` picks `sub_5B6D80` and `health < 0.6` picks `sub_5B6D30`**. What the two
    /// functions SWITCH is still unread, and this port has no weapon-mode seam to drive with them,
    /// so the threshold is recorded here rather than carried as an unused constant.
    ///
    /// ⚠️ NOT reproduced, deliberately: the grenade branch. Its gate is
    ///
    /// ```c
    /// if ( sub_5B7900(unit)                 /* a grenade is carried */
    ///      && ( v79 == 0                    /* ...my weapon is NOT assault-class */
    ///           || sub_5B4310(...) != 0 ) ) /* ...or the grenade would catch a SECOND enemy */
    /// ```
    ///
    /// and `sub_5B4310` is **"would a grenade thrown at this target catch at least one more enemy"**
    /// -- it takes the grenade's own blast radius (`sub_537850` of the hands item, class `4`) and
    /// walks the tree of visible enemies looking for one within it OTHER than the target. The first
    /// recon pass guessed it meant "may I throw from here", and building on that guess would have had
    /// assault bodies lobbing grenades at lone targets
    ///
    /// This port cannot take the branch either way: its throw path fires only when the body's ACTIVE
    /// item is already throwable (`sub_516A10(storage, 772)`), which for an AI body is its hands --
    /// the quick-access flag is the player's, and nothing here ever makes a backpack grenade active.
    /// With a grenade in the hands `v79` is `0` and the engine throws unconditionally, which is what
    /// this port already does; the group test only ever decides the case this port cannot reach. See
    pub(super) fn tick_attack(&mut self, inputs: &Inputs) -> bool {
        if let Some(hex) = inputs.target_hex {
            // `*(this+84/88) = the target's cell`, written every time a target is picked.
            self.last_enemy_seen = Some(hex);
        }
        if !inputs.has_usable_weapon && !inputs.tech {
            self.state = AssaultState::WeaponSearch;
            self.phase = TurnPhase::Working;
            return false;
        }
        if !inputs.target_found {
            self.remembered_enemy = self.last_enemy_seen;
            self.state = AssaultState::Pursuit;
            self.phase = TurnPhase::Working;
            return false;
        }
        match inputs.interrupt {
            Interrupt::OutOfMovePoints => {
                self.phase = TurnPhase::Spent;
                false
            }
            Interrupt::Reaction | Interrupt::NewEnemy => {
                // `sub_473D30(this+24)` runs BEFORE `phase = 1` -- the retake decides on
                // the FULL visible set again. Now an observable clear, not a no-op.
                self.clear_ignored();
                self.phase = TurnPhase::Started;
                // `LABEL_63: v79 = 1` -- these two codes are the ones that re-dispatch.
                true
            }
            Interrupt::NoLineOfFire => {
                // "подойдем поближе". The route is built toward the target; with no route the
                // engine sets phase 3 and stops, with one it queues the walk and keeps the turn.
                //
                // BEFORE that, the target goes into the ignore list (`sub_576700`; the
                // push itself lives in `AiSide::attack_chain`, which knows the entity number) and
                // `sub_5A3490` asks whether the approach is worth its move points; a next target
                // surviving the list re-focuses the node (next frame in this port) instead of
                // walking up to a body it cannot shoot.
                if (inputs.next_target.is_some() && inputs.can_act) || inputs.route_available {
                    self.phase = TurnPhase::Working;
                } else {
                    self.phase = TurnPhase::Spent;
                }
                false
            }
            Interrupt::None => {
                if inputs.aimed_at_target {
                    self.state = AssaultState::Attack;
                    true
                } else {
                    self.phase = TurnPhase::Working;
                    false
                }
            }
        }
    }

    /// `thinkPursuit` (`sub_5A6F70`, state `5`) -- read in full, 1205 bytes. **`FixedEnemyNode` has
    /// no state like this: its six handlers contain no pursuit at all.**
    ///
    /// ```text
    /// enemy found -> "|A|thinkPursuit: я увидел врага!", alert allies (22.0), sub_5A5730
    /// interrupt == 7 -> "не хватило мувпоинтов", clear it, phase = 3
    /// standing on the remembered cell:
    ///     not facing the way it wants -> queue the rotation, phase = 2
    ///     facing it -> "никого не догнал - переход стационарное состояние": state = 0, phase = 2
    /// otherwise -> "идем в заданную точку", route to the cell:
    ///     empty route -> remembered cell = where the body stands, RETURN TRUE (re-dispatch, and
    ///                    the next pass therefore takes the "standing on it" branch)
    ///     a route -> queue the walk, phase = 2
    /// ```
    ///
    /// The give-up branch is the one that matters for the port's shape: it lands the body in
    /// `thinkFixed` **where it is standing**, and the log line says so in the engine's own words.
    /// Nothing anywhere in this class walks back to a post.
    pub(super) fn tick_pursuit(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = AssaultState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
            return false;
        }
        if inputs.at_remembered_position || self.remembered_enemy.is_none() {
            // "никого не догнал". Straight into thinkFixed, on the spot.
            self.state = AssaultState::Fixed;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.route_available {
            self.phase = TurnPhase::Working;
            false
        } else {
            // The engine writes the body's own cell into `+72/+76` here and re-dispatches, so the
            // very next pass reads "standing on it" and gives up. Dropping the cell is the same
            // thing said in this port's terms.
            self.remembered_enemy = None;
            self.phase = TurnPhase::Working;
            true
        }
    }

    /// `thinkWeaponSearch` (`sub_5A7480`, state `3`) -- body read in full by the second recon pass
    /// which is what replaced the port's earlier
    /// "not read, so do nothing" arm.
    ///
    /// ```text
    /// sub_5B8690(0.0)
    /// if sub_5B59A0(unit, &target_cell):        // already standing on the cell
    ///     if sub_5A4980(this) == 0: phase = 3   // nothing to pick up -- give the turn up
    ///     return 0                              // ...and on success sub_5A4980 sets state = 4
    /// if the activity queue is busy: return 0
    /// if target_cell == the body's own cell:    // the remembered cell has gone stale
    ///     sub_55C270(router, 0, &out, 0)        // ask the router for candidates
    ///     if none: phase = 3; return 0
    ///     target_cell = the first candidate
    /// if interrupt == 7: interrupt = 0; phase = 3; return 0
    /// build the route:
    ///     empty  -> target_cell = own cell; RETURN 1 (re-dispatch into the arrival branch)
    ///     a route-> queue the walk, subscribe to interrupt 7; phase = 2; return 0
    /// ```
    ///
    /// **`sub_5A7480` never writes `state` itself** -- the move to `thinkWeaponTake` is made by the
    /// shared helper `sub_5A4980` ("недалеко есть оружие - переход к его захвату!", `0x6968F0`),
    /// which is [`Inputs::weapon_taken`] here. And its `return 1` is a RE-DISPATCH of the same
    /// handler, not a next state -- the dispatcher's own `while (handler(...)) ;`.
    ///
    /// ⚠️ **`sub_5B59A0(unit, &cell)` ("standing on it") and `cell == the unit's own square" ("gone
    /// stale") are the same question asked of the same field**, `+72/+76`, and round 2 records both
    /// without telling them apart. This port treats "no remembered cell" as both, and says so rather
    /// than inventing a distinction: the branch they share -- try the pickup, else give the turn up
    /// -- is identical in either reading.
    ///
    /// ⚠️ The router's candidate query (`sub_55C270`) and the pickup helper (`sub_5A4980`) have
    /// nothing behind them in this port: no body picks anything up and nothing offers a cell with a
    /// weapon on it. An unarmed assault body therefore gives its turn up here every turn -- which is
    /// the engine's own answer on a map with nothing to walk to, and NOT an invented dead end.
    pub(super) fn tick_weapon_search(&mut self, inputs: &Inputs) -> bool {
        if inputs.at_remembered_position || self.remembered_enemy.is_none() {
            if inputs.weapon_taken {
                self.state = AssaultState::WeaponTake;
            } else {
                // "нечего подбирать" -- `phase = 3`, and the STATE does not move: `sub_5A7480`
                // never writes it.
                self.phase = TurnPhase::Spent;
            }
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
            return false;
        }
        // An empty route parks the cell on the body's own square and RE-DISPATCHES (`ret = 1`); the
        // pass that follows therefore takes the branch above and terminates there. Dropping the cell
        // is the same sentence in this port's terms, exactly as in `tick_pursuit`.
        if !inputs.route_available {
            self.remembered_enemy = None;
            self.phase = TurnPhase::Working;
            return true;
        }
        self.phase = TurnPhase::Working;
        false
    }

    /// `thinkWeaponTake` (`sub_5A7860`, state `4`) -- body read in full, 253 bytes
    ///
    /// ```text
    /// sub_5B8690(0.0)
    /// if sub_5B8460(&target_cell, &AssaultWeaponComparator::vftable):  // the weapon there fits
    ///     state = 0                                    // -> thinkFixed, armed
    /// else if interrupt == 7:
    ///     interrupt = 0; phase = 3
    /// else if !sub_5B59A0(unit, &target_cell) || sub_5A4980(this) == 0:
    ///     phase = 2; state = 0                         // did not arrive / nothing to take
    /// return 0
    /// ```
    ///
    /// Two things the port must not lose: the handler **always returns `0`** (one tick, one step),
    /// and **its only exit is `state = 0`**. There is no walk home to go to -- the "took it" and the
    /// "could not" branches differ only in whether `phase = 2` is written as well.
    pub(super) fn tick_weapon_take(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_taken {
            self.state = AssaultState::Fixed;
        } else if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
        } else {
            // `!sub_5B59A0(unit, &cell) || sub_5A4980(this) == 0` -- and with the first branch
            // already ruled out, this port's single `weapon_taken` makes the second disjunct true,
            // so the arm is unconditional here. The engine's own answer is the same state either
            // way; only the `phase = 2` differs.
            self.phase = TurnPhase::Working;
            self.state = AssaultState::Fixed;
        }
        false
    }

    /// One frame -- the dispatcher of `sub_5A4560`, which is the same shape as [`LeafNode::tick`]'s
    /// (`sub_5B8750` pre-gate, `sub_5C3800` combat gate, then `while (handler(...)) ;`).
    ///
    /// # The states whose bodies are NOT reproduced
    ///
    /// * [`AssaultState::Stopped`] (`sub_561140`) does nothing because the ORIGINAL does nothing --
    ///   its whole body is `xor al, al; ret 4`. Not a stub.
    /// * [`AssaultState::Interrupted`] (`sub_5A7430`) and [`AssaultState::WaitMove`]
    ///   (`sub_5A6F40`) are reproduced from the instruction stream; see [`AssaultState`].
    ///
    /// Every other slot now carries the engine's own body: states `3` and `4` were read by the
    /// second recon pass and are no longer the do-nothing arms this port shipped first.
    pub fn tick(&mut self, inputs: &Inputs) -> Ticked {
        let mut steps: u32 = 0;

        if inputs.previous_action_busy {
            return Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0,
            };
        }
        if !inputs.in_combat {
            return Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0,
            };
        }

        loop {
            if steps >= MAX_STEPS_PER_FRAME {
                break;
            }
            steps += 1;

            let keep = match self.state {
                AssaultState::Fixed => self.tick_fixed(inputs),
                AssaultState::LookRound => self.tick_look_round(inputs),
                AssaultState::Attack => self.tick_attack(inputs),
                AssaultState::Pursuit => self.tick_pursuit(inputs),
                AssaultState::WeaponSearch => self.tick_weapon_search(inputs),
                AssaultState::WeaponTake => self.tick_weapon_take(inputs),
                // `xor al, al; ret 4` -- the original's whole body.
                AssaultState::Stopped => false,
                // `sub_5A6F40`: `sub_5B8230(this + 72)` — общий ходячий помощник; пока он
                // отвечает 1 (маршрут играет), узел держит кадр, и только его «0» пишет
                // `state = 0`. У порта помощника выполняет `AiSide::act` (ходьба и хвост
                // подбора на прибытии), поэтому здесь кадр ДЕРЖИТСЯ, а не читает готовый
                // ответ: ответ приходит действием кадра. Явный `sub_machine_finished == true`
                // — контракт «помощник уже ответил 0» для тестов и восстановления узла.
                AssaultState::WaitMove => {
                    if inputs.sub_machine_finished {
                        self.state = AssaultState::Fixed;
                    }
                    false
                }
                AssaultState::Interrupted => {
                    // `mov [ecx+0x28], 0` comes FIRST, before the branch on the code.
                    self.state = AssaultState::Fixed;
                    if inputs.interrupt == Interrupt::OutOfMovePoints {
                        self.phase = TurnPhase::Spent;
                        false
                    } else {
                        // Код 0 — «pop фронта игнора `+120`»
                        // (`0x5a743c jne` перепрыгивает pop только для НЕнулевого кода),
                        // после чего `mov al, 1` — re-dispatch в том же кадре. Очередь
                        // игноров разгружается по одному: тот, кого штурмовик не смог
                        // достать, вернётся в набор, когда до него дойдёт черёд.
                        if inputs.interrupt == Interrupt::None {
                            self.pop_ignored_front();
                        }
                        true
                    }
                }
            };

            if !keep {
                break;
            }
        }

        if self.phase.is_spent() || !inputs.can_act {
            self.phase = TurnPhase::Clear;
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps,
            }
        } else {
            Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps,
            }
        }
    }
}
