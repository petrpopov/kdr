//! M7.4: the behaviour tree's leaf -- a node IS a state machine, `sub_59CCE0`.
//!
//! An AI side's turn is one tick of its tree root (`sub_557040`, root in `ComputerPlayer+12`), and
//! the tick returns a completion fraction the progress bar divides by the tree's own weight (a leaf
//! weighs `1.0`, a `SubteamNode` the sum of its children).
//!
//! # The driver's contract
//!
//! ```text
//! done = 0.0
//! if previous action is still playing (sub_5B8750): return done      -- no switch at all
//! if NOT in combat (sub_5C3800 != 0): report the turn played out, return 1.0
//! loop:
//!     match state:                                   -- the node's own field, +0x28
//!         0..=5 -> keep = handler()                  -- handler returns a bool
//!         7     -> if the sub-machine finished, state = 3; leave the loop IMMEDIATELY,
//!                  without consulting `keep`
//!         _     -> leave the loop, `keep` unchanged
//!     if keep { continue }                           -- a true answer re-dispatches THIS FRAME
//! finish: sub_5B8160 decides the fraction, return it
//! ```
//!
//! Two things in there are load-bearing and easy to lose:
//!
//! * **The fraction is binary.** `sub_5B8160` returns `1.0` when the node's phase is `3` or its
//!   list source is exhausted, and `0.0` otherwise -- never anything between.
//! * **Only `thinkAttack` ever returns true**, which is what lets an attack resolve and then keep
//!   the machine running in the same frame. The other five always report false.
//!
//! **The whole machine sits behind the combat gate**: out of combat a leaf does not think at all,
//! it declares the turn spent and returns `1.0`.
//!
//! # The six states and where they go
//!
//! Names are the engine's own -- it prints them (`|F|thinkBase:` and so on).
//!
//! | state | goes to | when |
//! |---|---|---|
//! | `thinkBase` | `WeaponSearch` | no usable weapon |
//! | | `Attack` | a target was found |
//! | | `KitTake` (7) | an item cell is parked on the node (KDR-131: the case used to be read as "PursueLastSeen", but its handler's own strings, `sub_5B8230`, name a medkit) |
//! | | itself | otherwise, asking for a retry |
//! | `thinkLookRound` | `Attack` | a target was found |
//! | | `Base` | the three-step sweep finished |
//! | | itself | mid-sweep |
//! | `thinkAttack` | `WeaponSearch` | the weapon stopped being usable |
//! | | `Return2Base` | the target is gone ("врагов нет - на базу") -- and NOTHING else |
//! | | itself | an interrupt fired; the code decides the phase, not the state |
//! | | itself | still turning onto the target -- the ONLY handler that re-dispatches |
//! | `thinkReturn2Base` | `Base` | home reached, or no route left to walk |
//! | | itself | still walking |
//! | `thinkWeaponSearch` | `WeaponTake` | a weapon site is known AND a route was built |
//! | | itself | otherwise |
//! | `thinkWeaponTake` | `Return2Base` | taken, lost, or no route |
//! | | itself | still approaching |
//!
//! A separate INTERRUPT field (`+0x24`) carries a CODE, not a flag, and `thinkAttack` switches on
//! it: `7` ends the turn where the body stands, `4`/`5` retake the turn from the top, `1` puts the
//! target in an ignore list and re-decides in the same frame. See
//! [`crate::logic::activity::Interrupt`] and `tick_attack`'s own doc -- M8.1 read `sub_59CEB0` in
//! full and corrected a revision that sent all three to `Return2Base`.
//!
//! ⚠️ It is not the state field (`+0x28`) -- the shared `7` is a coincidence, and conflating them
//! would fuse two different machines.
//!
//! # What this module is, and is not
//!
//! It reproduces the DISPATCH and the TRANSITIONS -- the shape recon recovered. The bodies of the
//! states are stubs with the recovered transition conditions expressed as inputs, because what each
//! one does to the world (route building, weapon comparison, firing) reaches into subsystems the
//! port either lacks or has not tied to the AI yet.
//!
//! ⚠️ **Evidence level: decompiler pseudocode, not disassembly.** Recon note `0x59CCE0` carries
//! status `partial` and says so about ITSELF -- the six state bodies were read, but nothing in
//! them was checked against the instruction stream, and the sweep angles were not either. Who
//! writes the state field's own value `7` was not found in any of the six. So the dispatcher's
//! SHAPE is recovered and this table's conditions are a faithful transcription of that reading --
//! neither is disassembler-grade the way `hit_zone` or `attack::hits` are.

use serde::{Deserialize, Serialize};

use super::activity::{Interrupt, TurnPhase};
use super::movepoints::Gait;

/// The interrupt value the original checks its own interrupt field against.
pub const INTERRUPT_VALUE: i32 = 7;

/// How many times `Base` retries before it gives up and looks around.
///
/// PROVED BY DISASSEMBLER, `FixedEnemyNode::thinkBase` (`sub_59D950`):
///
/// ```asm
/// 0x0059df68  inc  dword ptr [edi + 0x38]
/// 0x0059df6b  mov  eax, dword ptr [edi + 0x38]
/// 0x0059df71  cmp  eax, dword ptr [0x697c28]
/// 0x0059df77  jge  0x59dfcb
/// ```
///
/// and the dword at `0x697c28` is `03 00 00 00`. It is a memory operand, not the immediate
/// Hex-Rays prints -- see [`ASSAULT_RETRY_LIMIT`], which is a DIFFERENT dword with a DIFFERENT
/// value.
pub const RETRY_LIMIT: u32 = 3;

/// The same counter for `AssaultEnemyNode::thinkFixed`, and it is **not the same number**.
///
/// PROVED BY DISASSEMBLER (`sub_5A6650`):
///
/// ```asm
/// 0x005a6931  inc  dword ptr [esi + 0x2c]
/// 0x005a6934  mov  eax, dword ptr [esi + 0x2c]
/// 0x005a693a  cmp  eax, dword ptr [0x697c40]
/// 0x005a6940  jge  0x5a6990
/// ```
///
/// and the dword at `0x697c40` is `02 00 00 00`. Both handlers increment FIRST and compare the new
/// value, so a `fixed` body stands still for two turns and sweeps on the third, while an `assault`
/// body stands still for ONE and sweeps on the second.
///
/// ⚠️ Hex-Rays prints both thresholds as immediates (`>= 3`, `>= 2`) and hides that each is a
/// separate `.rdata` dword. The values happen to be right; the reading is not.
pub const ASSAULT_RETRY_LIMIT: u32 = 2;

/// The step value at which the look-round sweep is over.
///
/// The sweep runs its field through `0 -> 1 -> 2` and leaves for `Base` when it reads `2`, so this
/// is `2` and the sweep costs three ticks, not four.
pub const LOOK_STEPS: u32 = 2;

/// The port's OWN bound on how many times one frame may re-dispatch. The original has no such
/// bound.
pub const MAX_STEPS_PER_FRAME: u32 = 32;

/// KDR-131: how many cells the ignore list of one node may hold.
///
/// The original's list is a `std::set` (`this+88` on `FixedEnemyNode`, `this+120` on
/// `AssaultEnemyNode`) with no bound at all; a side can never see more enemies than the
/// level spawned, so this is a memory bound, not a behaviour one.
pub const IGNORED_TARGETS_CAP: usize = 16;

/// KDR-131 волна C: дальность «слуха» группы в `sub_596A40(group, self, 0, &enemy, range)` —
/// на сколько юнитов расходится «я увидел врага!». У КАЖДОГО класса своя константа в своём
/// обработчике, и это не один общий параметр:
///
/// * `34.0` — `FixedEnemyNode::thinkBase`, `[ДИЗ 0x697c20: movss xmm0, [0x697c20]]`, байты
///   `00 00 08 42` = `34.0f` (кэш-аннотация 5A13D0, обе константы сверены байтами образа);
/// * [`AI_ALERT_RANGE_ASSAULT`] (`22.0`) — штурмовик и патруль.
pub const AI_ALERT_RANGE_FIXED: f32 = 34.0;

/// KDR-131 волна C: `22.0` у штурмового класса (`0x697c3c`, `00 00 b0 41` — думаюFixed/
/// thinkLookRound/thinkPursuit) и у патрульного (`0x697c30` — thinkPatrol, а также ветки
/// «я увидел врага!» thinkThingTake/thinkCure/thinkPursuit). Гвардия слышит дальше всех —
/// стоит на посту и потому держит большую связь.
pub const AI_ALERT_RANGE_ASSAULT: f32 = 22.0;

/// The six named states plus the two the dispatcher handles without a handler of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// `thinkBase`.
    Base,
    /// `thinkLookRound`.
    LookRound,
    /// `thinkAttack`.
    Attack,
    /// `thinkReturn2Base`.
    Return2Base,
    /// `thinkWeaponSearch`.
    WeaponSearch,
    /// `thinkWeaponTake`.
    WeaponTake,
    /// KDR-131: the dispatcher's own case `7` -- `thinkMedkitTake`.
    ///
    /// ⚠️ This RENAMES the port's earlier `PursueLastSeen`, and the rename is a recon result, not a
    /// cosmetic pass. The case has no printed state name, and the port had guessed "pursue the last
    /// seen enemy" for it. Reading the case's handler (`sub_5B8230`, shared with the assault class)
    /// against its own log strings says otherwise:
    ///
    /// ```text
    /// 0x697CFC  'thinkMedkitTake: мы подошли к аптечке - возьмем, если сможем'
    /// 0x697D3C  'thinkMedkitTake: не хватило мувпоинтов'
    /// ```
    ///
    /// The pair `this+64/+68` it walks to is the cell of an ITEM (a medkit), fed by `thinkBase`'s
    /// `sub_5B8840(this+64)` arm, and on arrival the helper calls `sub_5B64B0` -- "take it" -- and
    /// sends the node to state `3` (Return2Base). Nothing in the fixed class remembers an enemy's
    /// position; the chase is the ASSAULT class's `+72/+76` (`AssaultState::Pursuit`), which this
    /// port already carries separately.
    KitTake,
    /// State `6` -- "this node is switched off", written from OUTSIDE the machine by vtable slot 8.
    ///
    /// PROVED BY DATA + DISASSEMBLER, and it is the SAME pair of slots for both classes
    /// (`vtables.tsv`: `FixedEnemyNode 0x695BA0` slot 8 and `AssaultEnemyNode 0x69688C` slot 8 both
    /// hold `0x5A4B90`; slot 7 is `0x59CE60` for both):
    ///
    /// ```c
    /// int __thiscall sub_5A4B90(int *this) {     // slot 8 -- "stop"
    ///   int v1 = *this;
    ///   *(this + 10) = 6;                        // state = 6
    ///   return (*(int (**)(void))(v1 + 28))();   // ...then ask slot 7
    /// }
    /// bool __thiscall sub_59CE60(_DWORD *this) { // slot 7 -- "is stopped?"
    ///   return *(this + 10) == 6 && *(this + 4) == 0;
    /// }
    /// ```
    ///
    /// `FixedEnemyNode`'s dispatcher has no handler for `6`, so the value falls into its default arm
    /// ("leave the loop, `keep` unchanged") and the node simply stops thinking -- which is the whole
    /// point. `AssaultEnemyNode` has a real table slot for it whose body is `xor al, al; ret 4`, i.e.
    /// the same nothing. See [`AssaultState::Stopped`] and [`LeafNode::stop`].
    ///
    /// ⚠️ This CORRECTS `docs/audit/recon-assault-node.md` §1, which read state `6` as an
    /// unreachable stub; the second pass (`docs/audit/recon-assault-node-round2.md` §3) found the
    /// two vtable slots and refuted it.
    Stopped,
}

impl State {
    /// The name the original prints for this state. [`State::KitTake`] has no dispatcher-level
    /// name, but its handler's own log strings print `thinkMedkitTake` -- see the variant.
    #[must_use]
    pub const fn printed_name(self) -> Option<&'static str> {
        match self {
            Self::Base => Some("thinkBase"),
            Self::LookRound => Some("thinkLookRound"),
            Self::Attack => Some("thinkAttack"),
            Self::Return2Base => Some("thinkReturn2Base"),
            Self::WeaponSearch => Some("thinkWeaponSearch"),
            Self::WeaponTake => Some("thinkWeaponTake"),
            // KDR-131: the case itself is nameless in the engine; the handler's own log strings
            // name it `thinkMedkitTake` (see the variant's doc).
            Self::KitTake => Some("thinkMedkitTake"),
            Self::Stopped => None,
        }
    }
}

/// Everything a handler asks about the world this frame.
///
/// ⚠️ `can_act` covers TWO different questions in the original -- the handlers' own "am I able to
/// do anything" test and the exit check's list-source test -- which recon did not separate. A
/// caller that means "this body is out of movement points" and sets it false will therefore also
/// declare the side's turn played out. Splitting it needs a fact this port does not have yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Inputs {
    /// The combat gate: out of combat a leaf does not think at all.
    pub in_combat: bool,
    /// The pre-gate: a previous action is still playing, so the machine is not entered.
    pub previous_action_busy: bool,
    /// See this struct's own warning -- one field standing in for two of the original's.
    pub can_act: bool,
    /// KDR-147/D6, аудит §2.1 (`docs/audit/2026-09-12-ai-inventory-finish.md`): `sub_5B60F0`
    /// проверяет ЧЕЛОВЕК ЛИ И СИДИТ ЛИ (`GraphHuman+48 == 1`, у порта
    /// [`super::movepoints::Stance::Crouch`]), а НЕ запас MP. Потребитель один —
    /// [`LeafNode::tick_attack`] после исчерпания ignore-набора: сидит → встать и повторить
    /// попытку, не сидит → ветка завершения. У техники («это не человек») ответ всегда `false`.
    pub is_sitting: bool,
    pub has_usable_weapon: bool,
    pub target_found: bool,
    /// KDR-131: the NEXT visible target after the current one, with the node's ignore list already
    /// subtracted -- `thinkAttack`'s `sub_5B7F10(visible, ignore, &rest)` difference set. `thinkAttack`'s
    /// interrupt-`1` branch consumes it: the current target goes into the list and this one becomes
    /// the focus on the following pass.
    pub next_target: Option<usize>,
    /// KDR-131: a shot was fired AT this body or within `5.0` units of it this turn --
    /// `FixedEnemyNode`'s event-`6` handler (`sub_59CDC0`, the secondary base's only body): not my
    /// own shot and (closer than 5.0 or I am the target) writes `2` into the idle counter `+56`, so
    /// the very next `thinkBase` sweeps instead of idling. THE ASSAULT CLASS DOES NOT DO THIS: its
    /// secondary base slot is `sub_5A4650`, which raises the shot-at flag instead (see
    /// [`Inputs::shot_at`]).
    pub shot_fired_nearby: bool,
    /// KDR-131: the cell of an item worth walking to -- `thinkBase`'s `sub_5B8840(this+64)` arm,
    /// which parks the node in state `7` (`State::KitTake`). `None` in this port unless a world
    /// answers it: no scene feeds item cells to the tree yet.
    pub kit_site: Option<usize>,
    pub remembered_enemy_position: bool,
    pub aimed_at_target: bool,
    /// M8.1: the node's interrupt field (`+0x24`), now carrying the original's own CODES rather
    /// than a yes/no. `thinkAttack` switches on it and treats the values differently -- see
    /// [`LeafNode::tick_attack`].
    pub interrupt: Interrupt,
    pub at_home: bool,
    pub route_available: bool,
    /// There is a cell worth walking to for a weapon. Read by [`LeafNode`] only: the assault class
    /// keeps that cell in the node itself (`+72/+76`, [`AssaultNode::remembered_enemy`]), which is
    /// the same field its chase uses.
    pub weapon_site_known: bool,
    /// A weapon was actually picked up -- **two different engine calls, one input.**
    ///
    /// `AssaultEnemyNode` asks the question twice with different functions: `sub_5A4980` ("недалеко
    /// есть оружие - переход к его захвату!") in `thinkWeaponSearch`, and `sub_5B8460(&cell,
    /// &AssaultWeaponComparator::vftable)` ("the weapon lying there passes my comparator") in
    /// `thinkWeaponTake`. Neither has anything behind it in this port -- no body picks anything up --
    /// so both are answered by this one permanently-false field rather than by two fields nobody
    /// fills. Said out loud because it IS a compression, not a reading.
    pub weapon_taken: bool,
    pub sub_machine_finished: bool,
    /// M9: this leaf is a `PatrolEnemyNode` rather than a `FixedEnemyNode`.
    ///
    /// The two are different classes with different dispatchers, and the difference that shows on
    /// screen is that **`PatrolEnemyNode` has no look-round state at all**: `sub_59F910` dispatches
    /// `0` thinkPatrol, `1` thinkAttack, `2` thinkWeaponSearch, `3` thinkThingTake,
    /// `4` thinkWeaponTake, `5` thinkCure, `6` thinkPursuit -- no `thinkLookRound`, and its state
    /// `0` walks every turn instead of standing still counting to three. Only `FixedEnemyNode`
    /// (`sub_59CCE0`) and `AssaultEnemyNode` sweep.
    ///
    /// Until the port has real per-behaviour node types this one flag stands in for the class,
    /// which is enough to stop a patrolling body from idling two turns in three.
    pub patrols: bool,
    /// M11: **"в меня стреляли"** -- `AssaultEnemyNode`'s own flag, byte `+68`.
    ///
    /// PROVED BY DISASSEMBLER (`sub_5A44A0` @ `0x5A44A0`, the only writer, reached through vtable
    /// slot 1 `sub_5A4650` on damage event `6`):
    ///
    /// ```asm
    /// 0x5a44b4  mov  eax, [esi+0x28]     ; the state field
    /// 0x5a44b7  cmp  eax, 2
    /// 0x5a44ba  jl   0x5a44c5
    /// 0x5a44bc  cmp  eax, 4
    /// 0x5a44bf  jle  0x5a454f            ; 2 <= state <= 4 -> the flag is NOT set
    /// ...
    /// 0x5a4511  movss xmm0, [0x697c18]   ; 00 00 a0 40 = 5.0f
    /// 0x5a451c  comiss xmm0, xmm1        ; 5.0 vs distance(me, impact point)
    /// 0x5a451f  ja   0x5a4531            ; closer than 5.0 -> remember
    /// 0x5a4524  call 0x5b5450            ; ...or I am the shot's actual target
    /// 0x5a453f  mov  [esi+0x3c], ecx     ; +60/+64 = the SHOOTER's cell
    /// 0x5a4548  mov  [esi+0x40], eax
    /// 0x5a454b  mov  byte ptr [esi+0x44], 1
    /// ```
    ///
    /// So it is set when a shot lands within `5.0` units of the body OR the body was the target,
    /// and **never while the node sits in state `2`/`3`/`4`** (attack, weapon search, weapon take).
    /// [`super::ai_turn::AiSide`] applies that last gate, because it is the only place in this port
    /// that can see the node's state at the moment damage lands.
    ///
    /// `FixedEnemyNode` has no such reaction at all -- its own contract (recon note `0x59CCE0`)
    /// lists neither the flag nor a state to go to.
    pub shot_at: bool,
    /// M11: **"мне сообщили о враге"** -- `AssaultEnemyNode`'s field `+48`, written by vtable slot
    /// 9 (`sub_5A5460`) when an ally within `22.0` units spots somebody.
    ///
    /// The broadcast is `sub_596A40(group, self, 0, &target, 22.0)`, called by `thinkFixed`,
    /// `thinkLookRound` and `thinkPursuit` the moment they print "я увидел врага!". PROVED BY
    /// DISASSEMBLER for the radius (`0x5a67da  movss xmm0, [0x697c3c]`, and `0x697c3c` holds
    /// `00 00 b0 41` = `22.0f`); `sub_596A40` walks the group's node list and calls slot `+36`
    /// (= slot 9 = `sub_5A5460`) on every OTHER node whose distance is `<= 22.0`.
    ///
    /// `sub_5A5460` keeps the CLOSEST report: with a report already stored it compares the stored
    /// cell's distance against the new one and only replaces when the new one is nearer.
    pub enemy_reported: bool,
    /// M11: the body stands on the cell it is pursuing -- `thinkPursuit`'s own test
    /// `*(this+72) == pos.x && *(this+76) == pos.y`.
    pub at_remembered_position: bool,
    /// M11: which cell the current target stands on -- the engine's `+84/+88`, written by
    /// `thinkAttack` every time it picks a target (`sub_5B5370(&v, target)` into `*(this+84/88)`).
    ///
    /// It is what `thinkAttack` copies into the pursuit cell when the target disappears, so without
    /// it an assault body would have nothing to chase and the difference this class exists for
    /// would collapse back into standing still.
    pub target_hex: Option<usize>,
    /// M11: `sub_5A5730` queued a repositioning walk (it returned `1`).
    ///
    /// That function is "take this target": it sets state `2` and phase `2` UNCONDITIONALLY at its
    /// very top (`0x5A5730`: `*(this+10) = 2; *(this+3) = 2;`), then picks a firing cell with
    /// `AssaultHexComparator` and only returns `1` when the body has to walk there. On `0` the
    /// caller **falls through to the pursuit triggers in the same frame**, which is why this is an
    /// input and not an invention -- see [`AssaultNode::tick_fixed`].
    ///
    /// Always `false` in this port today. The comparators themselves ARE ported now
    /// ([`HexComparator`]), and the FIXED leaf uses them through
    /// `crate::logic::ai_turn::AiWorld::reposition`; what is still missing is `sub_5A5730` itself,
    /// the assault class's own "take this target" step, whose other half (setting state `2` and
    /// phase `2` at the top) this port does unconditionally. Wiring the walk needs that function
    /// read, not the comparator -- see `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
    pub repositioning: bool,
    /// M9: this leaf is one of the TECH node classes (`FixedTechEnemyNode` `0x696E78`,
    /// `PatrolTechEnemyNode` `0x69709C`, `AssaultTechEnemyNode` `0x6974AC`).
    ///
    /// **A tech node cannot look for a weapon: it has no such state.** Measured, not assumed --
    /// `crate::logic::recon`'s state dictionary (`crates/kdgame/recon/AI-STATE-LOG-STRINGS.md`)
    /// carries "надо искать пушку!" for every human enemy class and NOT ONE `|FT|`/`|PT|`/`|AT|`
    /// line for it, nor any `thinkWeaponSearch`/`thinkWeaponTake`/`thinkCure` line. A vehicle's gun
    /// is bolted on; there is nothing to go and pick up.
    ///
    /// This matters because a vehicle carries no inventory, so the weapon test answers `false` for
    /// every one of them -- which sent all five vehicles of a live `h_house` run into a weapon hunt
    /// they could never finish, and they stood still for the whole battle.
    pub tech: bool,
    /// KDR-131 волна C: «граната в запасе» (`sub_5B7900`-вопрос БЕЗ переключения). Вторая
    /// половина гейта вооружённости `PatrolEnemyNode` (`thinkPatrol`/`thinkAttack`, оба раза
    /// `sub_5B7900(me) == 0 && sub_5B77E0(me, &PatrolWeaponComparator) == 0`): тело с одними
    /// гранатами вооружено и охотиться за стволом не идёт.
    pub has_grenade: bool,
    /// KDR-131 волна C: живая аптечка в запасе — `sub_5B5B70`-вопрос в чистом виде (у движка
    /// попутно удаляет пустышки; удаление у порта делает лечение — [`AiWorld::cure_ally`]).
    /// Читают ветки «нужно лечить» `thinkPatrol`/`thinkThingTake` и снятие пациента `thinkCure`.
    pub has_medikit: bool,
    /// KDR-131 волна C: раненый союзник (`sub_5B5100 < 50.0`), БЛИЖАЙШИЙ, не сам проситель.
    /// Порт-решение: писателя поля `+56` узла (кто именно паркует пациента) в корпусе не
    /// прочитано — ветка «нужно лечить» `thinkPatrol` известна по строке и переходу, поэтому
    /// мир отвечает кандидатом, а узел хранит его как пациента.
    pub wounded_ally: Option<usize>,
    /// KDR-131 волна C: клетка ближайшего лежащего предмета классов 35 (ствол|патроны|аптечка)
    /// — `sub_5B57C0(me, &cell, 35)`, ветка «увидел на уровне оружие, патроны или аптечку»
    /// `thinkPatrol`'a: на неё переписывается точка `+80/+84`, и узел уходит в `thinkThingTake`.
    pub item_site: Option<usize>,
    /// KDR-131 волна C: пациент в досягаемости лечения — планарная дистанция
    /// `sub_5B59FAD0 <= 1.5`. Заполняется из узла (чей пациент) и мира (сколько до него);
    /// `false` — идти (`55CAA0`-подход у движка, ходьба к клетке пациента у порта).
    pub patient_in_reach: bool,
    /// KDR-131 волна C: тело смотрит на СВОЙ исходный курс (порог `dword_7088D0` = 6°,
    /// тот же эпсилон, что у доворота на цель). Читает выход `sub_5A8910` — возврат
    /// НАПРАВЛЕНИЯ FixedTech считается выполненным, когда разница меньше порога.
    pub at_spawn_heading: bool,
}

/// What one frame of the node produced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ticked {
    /// `0.0` or `1.0`, never anything between -- see the module doc.
    pub fraction: f32,
    /// Whether the node reported its turn played out this frame.
    pub turn_spent: bool,
    /// How many times the dispatcher went round. `0` when the pre-gate or the combat gate stopped
    /// it before the loop.
    pub steps: u32,
}

/// One leaf of the behaviour tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeafNode {
    state: State,
    phase: TurnPhase,
    retries: u32,
    look_step: u32,
    patrol_target: Option<usize>,
    /// KDR-131: the ignore list -- `FixedEnemyNode`'s set at `+88` (`this+22` dword). `thinkAttack`
    /// puts a target it has no line of fire to into it (`sub_576700`, interrupt code `1`), decides
    /// against the difference (`sub_5B7F10`), and clears it the moment a fresh turn retakes the
    /// attack (`phase == 1`) or a reaction fires (codes `4`/`5`). A fixed-size array, not a
    /// `Vec`, because the node is [`Copy`] (the engine copies nodes around by value too -- the
    /// save stream writes them whole).
    ignored_targets: [usize; IGNORED_TARGETS_CAP],
    ignored_len: usize,
    /// KDR-131: the item cell `thinkMedkitTake` walks to -- `+64/+68`, written by `thinkBase`'s
    /// `sub_5B8840` arm on its way to state `7`.
    kit_target: Option<usize>,
    /// KDR-147/D6: одноразовый запрос «встать» (`sub_5B6D80`) из да-ветки `sub_5B60F0` —
    /// [`Self::tick_attack`] ставит его, `crate::logic::ai_turn::AiSide::attack_chain` снимает и
    /// зовёт мир. Не поле оригинала: у движка встать — вызов внутри обработчика, у порта мир
    /// вызывается из `act`, поэтому сигнал едет на узле один кадр.
    owe_stand_up: bool,
    /// KDR-131 хвост (2026-09-21): одноразовый запрос «сесть» (`sub_5B6D30`) из не-да ветки
    /// `sub_5B60F0` в [`Self::tick_attack`] — игнор-набор исчерпан, боец не сидит: сесть и
    /// сдать ход (`phase = 3`). Тот же порт-механизм, что и [`Self::owe_stand_up`].
    owe_sit_down: bool,
}

impl Default for LeafNode {
    fn default() -> Self {
        Self::new()
    }
}

impl LeafNode {
    /// A node parked in [`State::Base`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Base,
            phase: TurnPhase::Clear,
            retries: 0,
            look_step: 0,
            // `sub_59F2A0`, the `PatrolEnemyNode` constructor, zeroes `+80/+84` -- the patrol point
            // starts as the cell `(0, 0)`, NOT as the body's own position. Behaviourally that is
            // "a point the body is not standing on and almost certainly cannot reach", which is
            // this `None`: the first pass resets it to where the body stands, and the draw happens
            // on the pass after that.
            patrol_target: None,
            // KDR-131: the engine's set starts empty (the ctor zeroes the node before `thinkBase`
            // ever runs).
            ignored_targets: [0; IGNORED_TARGETS_CAP],
            ignored_len: 0,
            kit_target: None,
            owe_stand_up: false,
            owe_sit_down: false,
        }
    }

    #[must_use]
    pub fn state(&self) -> State {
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

    /// The patrol point this node is walking to -- the original's `+80/+84`, which **survives
    /// across turns**: a body walks to the same point for as many turns as it takes and only draws
    /// a new one once it arrives (recon note `0x5A13D0`).
    #[must_use]
    pub fn patrol_target(&self) -> Option<usize> {
        self.patrol_target
    }

    /// Store the patrol point. `None` is the original's "the route came back empty, put the point
    /// back where the body stands" -- the next pass then draws a fresh one.
    pub fn set_patrol_target(&mut self, target: Option<usize>) {
        self.patrol_target = target;
    }

    /// KDR-131: the ignore list -- the original's set at `+88`. Read by the caller to focus the
    /// node on a target the list does not name, and written by [`Self::push_ignored`].
    #[must_use]
    pub fn ignored_targets(&self) -> &[usize] {
        &self.ignored_targets[..self.ignored_len]
    }

    /// KDR-131: put a target into the ignore list -- `thinkAttack`'s interrupt-`1` branch
    /// (`sub_576700`, "нет линии огня - добавляем врага в список игнорирования"). A set in the
    /// engine: re-adding is a no-op.
    pub fn push_ignored(&mut self, target: usize) {
        let live = &self.ignored_targets[..self.ignored_len];
        if !live.contains(&target) && self.ignored_len < IGNORED_TARGETS_CAP {
            self.ignored_targets[self.ignored_len] = target;
            self.ignored_len += 1;
        }
    }

    /// KDR-131: clear the ignore list -- `sub_473D30(this+22)`, which `thinkAttack` runs when the
    /// turn is retaken (`phase == 1`) and on interrupt codes `4`/`5`.
    pub fn clear_ignored(&mut self) {
        self.ignored_len = 0;
    }

    /// KDR-131: the item cell [`State::KitTake`] walks to -- `+64/+68`.
    #[must_use]
    pub fn kit_target(&self) -> Option<usize> {
        self.kit_target
    }

    /// KDR-147/D6: снять одноразовый запрос «встать», если он стоит. `Some(())` — кадр обязан
    /// вызвать `AiWorld::stand_up` (`sub_5B6D80`) и отчитаться [`Act`](super::ai_turn::Act).
    pub fn take_stand_up_request(&mut self) -> Option<()> {
        self.owe_stand_up.then_some(())
    }

    /// KDR-131 хвост: снять одноразовый запрос «сесть», если он стоит. `Some(())` — кадр
    /// обязан вызвать `AiWorld::sit_down` (`sub_5B6D30`); результат мир игнорирует — у
    /// движка его тоже никто не читает (отказ по MP ход уже не спасает).
    pub fn take_sit_down_request(&mut self) -> Option<()> {
        self.owe_sit_down.then_some(())
    }

    /// KDR-131: store the item cell, or forget it (`None`) once it is reached or lost.
    pub fn set_kit_target(&mut self, cell: Option<usize>) {
        self.kit_target = cell;
    }

    /// Place the node in a given state, resetting the counters the entry rules reset. For tests and
    /// for a caller restoring a saved node.
    pub fn set_state(&mut self, state: State) {
        self.enter(state);
    }

    /// `sub_5A4B90` -- vtable slot 8, "switch this node off": `state = 6`, then ask slot 7.
    ///
    /// PROVED BY DATA (`vtables.tsv`: slot 8 of `FixedEnemyNode 0x695BA0` and of
    /// `AssaultEnemyNode 0x69688C` is the same `0x5A4B90`) and by the fourteen-byte body quoted on
    /// [`State::Stopped`]. It is written from OUTSIDE the machine -- no handler of either class
    /// writes `6` -- so this is a method and not a transition.
    pub fn stop(&mut self) {
        self.state = State::Stopped;
    }

    /// `sub_59CE60` -- vtable slot 7, "is this node switched off?": `state == 6 && *(this+4) == 0`.
    ///
    /// The second term is the node's CURRENT ACTIVITY slot, which lives outside this struct in this
    /// port ([`super::ai_turn::Sensed::previous_action_busy`] is its sense), so the caller passes it
    /// in rather than this pretending to know it.
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == State::Stopped && !action_busy
    }

    /// F1.3 волна F (KDR-131): `sub_5B8750(this, NULL)` — тик БЕЗ указателя `done`:
    /// пре-гейт пишет в фазу начало ([`TurnPhase::Clear`], `0`) и выходит, автомат не
    /// запускается. Так `sub_5969D0` обслуживает НЕкурсорных детей каждый кадр.
    pub fn tick_null(&mut self) {
        self.phase = TurnPhase::Clear;
    }

    /// M12: which comparator a STATIONARY leaf picks its firing cell with -- `sub_59D950`
    /// (`FixedEnemyNode::thinkBase`), and **it is not the class, it is the branch**.
    ///
    /// PROVED BY DATA (the engine's own log lines, printed one instruction before each branch's
    /// comparator constructor) + PSEUDOCODE for the branching:
    ///
    /// | branch | printed | constructor | kind |
    /// |---|---|---|---|
    /// | `sub_5B4950(me, &set) != 0` -- MY OWN visible-enemy set is not empty | `\|F\|thinkBase: я увидел врага!` (`0x695C0C`) | `sub_5B30D0` | [`HexComparatorKind::Assault`] |
    /// | otherwise, the GROUP's reported set (`sub_5B4AC0`) yields one | `\|F\|thinkBase: моя команда засекла врага!` (`0x695C2C`) | `sub_5B30F0` | [`HexComparatorKind::Fixed`] |
    ///
    /// So a guard who spots you HIMSELF walks up to the assault stand-off ring, and a guard acting
    /// on a radio call barely leaves his post. This is the only place in the corpus where one node
    /// swaps its comparator at runtime, and it is the reason a "fixed" body in the original
    /// sometimes charges -- `docs/audit/recon-hex-comparators.md` §8, which closed the question its
    /// own first pass left open.
    ///
    /// ⭐ **KDR-7 (N3): the `Fixed` branch is reachable.** The group's answer is `sub_5B4AC0`
    /// (`level::scene::GameScene::group_visible_hostiles`), asked in `thinkBase`'s own branch
    /// order -- only when the body's own vision found nothing -- and its first number then FEEDS
    /// the body a target (`Sensed::group_spotted_enemy`, `GameScene::sense`). ⚠️ Which member of
    /// the set the engine hands the body was not read; the port hands the FIRST (the set's own
    /// ascending order). Recorded in `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
    #[must_use]
    pub const fn comparator_kind(saw_enemy_himself: bool) -> HexComparatorKind {
        if saw_enemy_himself {
            HexComparatorKind::Assault
        } else {
            HexComparatorKind::Fixed
        }
    }

    /// Move to `state` and reset whichever counter that entry invalidates.
    ///
    /// `retries` belongs to `Base` and `look_step` to `LookRound`, so each is cleared whenever its
    /// own state is left or re-entered. Leaving `LookRound` for `Base` clears BOTH -- the sweep is
    /// over and the base's own retry budget starts fresh.
    fn enter(&mut self, state: State) {
        if state != State::Base {
            self.retries = 0;
        }
        if state == State::LookRound || self.state == State::LookRound {
            self.look_step = 0;
        }
        if self.state == State::LookRound && state == State::Base {
            self.retries = 0;
        }
        self.state = state;
    }

    fn tick_base(&mut self, inputs: &Inputs) -> bool {
        // A tech node has no weapon-search state to go to -- see [`Inputs::tech`]. An unarmed
        // vehicle (`armored_vechicle`, whose whole weapon block is zeroes) simply carries on with
        // whatever its behaviour is, exactly as its own class would.
        if !inputs.has_usable_weapon && !inputs.tech {
            self.enter(State::WeaponSearch);
            false
        } else if inputs.target_found {
            // KDR-131: a fresh attack retakes the turn (`phase == 1` in the engine), and the retake
            // runs `sub_473D30(this+22)` -- the ignore list does not survive into a new engagement.
            self.clear_ignored();
            self.enter(State::Attack);
            false
        } else if inputs.kit_site.is_some() {
            // KDR-131: `sub_5B8840(this+64)` -- an item cell is parked on the node and the node
            // goes to state `7` (`thinkMedkitTake`). The earlier reading sent an empty-armed guard
            // to "PursueLastSeen" here; the handler's own strings name a medkit.
            self.kit_target = inputs.kit_site;
            self.enter(State::KitTake);
            self.phase = TurnPhase::Working;
            false
        } else if inputs.patrols {
            // `PatrolEnemyNode`'s state `0` is `thinkPatrol`, which WALKS. It has no look-round
            // state to fall into and no idle counter -- see [`Inputs::patrols`]. The caller drives
            // the walk itself (`AiSide::patrol_step`), so the node just holds the turn open for it.
            self.phase = TurnPhase::Working;
            false
        } else {
            // `if ( (int)++*(_DWORD *)(this + 56) >= 3 )` -- the original increments FIRST and
            // compares the NEW value, so a body stands still for exactly TWO turns and sweeps on
            // the THIRD. Comparing before the increment (which this did until the recon note on
            // `0x59D950` read the branch) cost one extra idle turn per sweep.
            //
            // KDR-131: the event-`6` handler (`sub_59CDC0`) writes `2` straight into this counter
            // when a shot lands on the body or within 5.0 of it, so the very next idle pass reads
            // `++2 >= 3` and sweeps AT ONCE instead of after its two quiet turns.
            if inputs.shot_fired_nearby {
                self.retries = RETRY_LIMIT - 1;
            }
            self.retries += 1;
            if self.retries >= RETRY_LIMIT {
                // "пора оборачиваться": `+12 = 2`, `+40 = 1`, `+56 = 0` -- the turn goes ON, the
                // sweep's first leg is queued as an activity. `enter` clears the counter.
                self.enter(State::LookRound);
                self.phase = TurnPhase::Working;
            } else {
                // "еще не время обернуться": `+12 = 3` and nothing else. The body does NOTHING.
                self.phase = TurnPhase::Spent;
            }
            false
        }
    }

    fn tick_look_round(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            self.enter(State::Attack);
            false
        } else if self.look_step >= LOOK_STEPS {
            self.enter(State::Base);
            self.phase = TurnPhase::Spent;
            false
        } else {
            self.look_step += 1;
            false
        }
    }

    /// `thinkAttack` -- rewritten for M8.1 against the body of `sub_59CEB0`, read in full.
    ///
    /// ⚠️ **This corrects the previous revision, which sent every interrupt to `Return2Base`.** The
    /// engine's own `switch` over the interrupt field does three DIFFERENT things, and none of them
    /// is a state change:
    ///
    /// | code | printed line | what it does |
    /// |---|---|---|
    /// | `7` | "закончились мувпоинты" | clears the code, `phase = 3`. **State stays `Attack`.** |
    /// | `4`/`5` | "сработала реакция или увидел нового врага" | clears the code AND the ignore list, `phase = 1` -- the turn is retaken from the top |
    /// | `1` | "нет линии огня - добавляем врага в список игнорирования" | puts the target in the ignore list and re-decides; the only branch that returns non-zero |
    ///
    /// `Return2Base` is reached by ONE path only -- "врагов нет - на базу", i.e. no target at all.
    ///
    /// # KDR-131: the ignore list makes code `1` live
    ///
    /// The branch used to be reported unreachable "because this port has no ignore list". The list
    /// is a field of the NODE ([`Self::ignored_targets`], the engine's set at `+88`), so it belongs
    /// here and not to the world. The engine's own arithmetic, carried literally:
    ///
    /// * the current target goes into the list (`sub_576700`);
    /// * the difference "visible minus ignored" (`sub_5B7F10`) is re-asked -- a non-empty answer
    ///   means another target exists, `phase = 2`, and the handler returns `1` (the dispatcher
    ///   re-runs it in the SAME frame); this port moves that re-focus to the next frame, which is
    ///   already its own "one action per frame" convention (see [`Inputs::next_target`]);
    /// * an empty answer falls to `sub_5B60F0`.
    ///   ⭐ KDR-147/D6, аудит §2.1 (`docs/audit/2026-09-12-ai-inventory-finish.md`): тот помощник
    ///   спрашивает НЕ «остались ли MP», а «ЧЕЛОВЕК ЛИ И СИДИТ ЛИ» (`GraphHuman+48 == 1`):
    ///   сидит → встать (`sub_5B6D80`), очистить ignore и повторить попытку (`phase = 2`); не
    ///   сидит → ветка завершения (`phase = 3`), со своей установкой стойки у движка (не
    ///   воспроизведено — тела функций `5B6D80`/`5B6D30` в корпусе не читаны, см. доку
    ///   [`AssaultNode::tick_attack`] про ту же пару). Само вставание — действие кадра, его
    ///   выполняет мир через `AiSide::attack_chain` ([`Self::owe_stand_up`]).
    ///   Прежняя подстановка `can_act` меняла поведение при одинаковом запасе MP — именно её
    ///   аудит и снял.
    fn tick_attack(&mut self, inputs: &Inputs) -> bool {
        // As in `tick_base`: a tech node has nowhere to go looking. See [`Inputs::tech`].
        if !inputs.has_usable_weapon && !inputs.tech {
            self.enter(State::WeaponSearch);
            return false;
        }
        if !inputs.target_found {
            // "врагов нет - на базу".
            self.enter(State::Return2Base);
            return false;
        }
        match inputs.interrupt {
            Interrupt::OutOfMovePoints => {
                // The turn is over where it stands; the node is still attacking next turn.
                self.phase = TurnPhase::Spent;
                false
            }
            Interrupt::Reaction | Interrupt::NewEnemy => {
                // "сработала реакция или увидел нового врага": `sub_473D30(this+22)` FIRST, then
                // `phase = 1` -- the retake sees the FULL set again. KDR-131: with the list on the
                // node this is now an observable clear, not the no-op it used to be.
                self.clear_ignored();
                self.phase = TurnPhase::Started;
                false
            }
            Interrupt::NoLineOfFire => {
                // "нет линии огня - добавляем врага в список игнорирования". The push itself
                // happens in `AiSide::attack_chain`, which is the only place that knows the
                // target's ENTITY NUMBER (the engine pushes the entity, `sub_576700(&list,
                // &target)`; this port's list is keyed the same way).
                if inputs.next_target.is_some() {
                    // Another target survives the list: `phase = 2`, return `1` -- the dispatcher
                    // re-runs `thinkAttack`, which now decides on the difference set. The port's
                    // re-focus lands on the next frame (see `Inputs::next_target`).
                    self.phase = TurnPhase::Working;
                } else if inputs.is_sitting {
                    // KDR-147/D6: `sub_5B60F0` ответил «человек и сидит» — встать (`sub_5B6D80`),
                    // очистить ignore и повторить попытку (`phase = 2`). Вставание делает мир
                    // одним действием кадра (`AiWorld::stand_up`), поэтому узел лишь ставит
                    // одноразовый запрос; встав, тело на следующем кадре перерешает с полным
                    // набором — у стоящего линия огня может открыться.
                    self.clear_ignored();
                    self.owe_stand_up = true;
                    self.phase = TurnPhase::Working;
                } else {
                    // Не сидит — ветка завершения `sub_59CEB0`: сесть (`sub_5B6D30`) и
                    // `phase = 3`. Список при выходе НЕ чистится: чистит его только да-ветка
                    // (и ретейк `phase == 1` / коды `4`/`5`).
                    self.owe_sit_down = true;
                    self.phase = TurnPhase::Spent;
                }
                false
            }
            Interrupt::None => {
                if inputs.aimed_at_target {
                    self.state = State::Attack;
                    true
                } else {
                    false
                }
            }
        }
    }

    fn tick_return_to_base(&mut self, inputs: &Inputs) -> bool {
        // KDR-131 волна C: у техники state 2 — `sub_5A8910`, возврат НАПРАВЛЕНИЯ: тело не
        // ходит, «дошёл» означает «снова смотрит на исходный курс» (разница < 6°). Маршрута
        // домой у неё тоже нет — вопрос route_available пропускáется целиком.
        let home_reached = if inputs.tech {
            inputs.at_spawn_heading
        } else {
            inputs.at_home
        };
        if home_reached {
            self.enter(State::Base);
            false
        } else if inputs.interrupt != Interrupt::None || !inputs.can_act {
            self.phase = TurnPhase::Spent;
            false
        } else if !inputs.tech && !inputs.route_available {
            self.enter(State::Base);
            false
        } else {
            false
        }
    }

    fn tick_weapon_search(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_site_known && inputs.route_available {
            self.enter(State::WeaponTake);
            false
        } else if inputs.interrupt != Interrupt::None || !inputs.can_act {
            self.phase = TurnPhase::Spent;
            false
        } else if inputs.weapon_site_known {
            // The site is known but no route reaches it -- the recovered handler asks for a retry
            // here rather than idling, and an earlier revision of this port dropped that branch.
            self.phase = TurnPhase::Spent;
            false
        } else {
            false
        }
    }

    fn tick_weapon_take(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_taken {
            self.enter(State::Return2Base);
            false
        } else if inputs.interrupt != Interrupt::None {
            self.phase = TurnPhase::Spent;
            false
        } else if !inputs.weapon_site_known || !inputs.route_available {
            self.enter(State::Return2Base);
            false
        } else {
            false
        }
    }

    /// One frame -- the dispatcher of the module doc.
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
                State::Base => self.tick_base(inputs),
                State::LookRound => self.tick_look_round(inputs),
                State::Attack => self.tick_attack(inputs),
                State::Return2Base => self.tick_return_to_base(inputs),
                State::WeaponSearch => self.tick_weapon_search(inputs),
                State::WeaponTake => self.tick_weapon_take(inputs),
                // KDR-131: `sub_5B8230`, shared with the assault class. Its `return 1` keeps the
                // dispatcher's frame (the walk plays); its `return 0` says "arrived and taken", and
                // the DISPATCHER is what writes the next state -- state `3` for the fixed class
                // (Return2Base). `sub_machine_finished` is that "arrived and taken".
                State::KitTake => {
                    if inputs.sub_machine_finished {
                        self.enter(State::Return2Base);
                    }
                    break;
                }
                // The dispatcher's DEFAULT arm: `sub_59CCE0` has no `case 6`, so the value leaves
                // the loop with `keep` untouched and the node thinks no further. See
                // [`State::Stopped`].
                State::Stopped => break,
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

// ---------------------------------------------------------------------------
// AssaultEnemyNode -- a DIFFERENT class with a DIFFERENT dispatcher
// ---------------------------------------------------------------------------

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

/// KDR-131 хвост (2026-09-21): радиус рассыпки клетки погони — второй аргумент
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
    state: AssaultState,
    phase: TurnPhase,
    /// `+44`, the idle counter of `thinkFixed`. NOT the same field as [`LeafNode`]'s `+56`.
    retries: u32,
    /// `+20`, the sweep leg of `thinkLookRound`.
    look_step: u32,
    /// `+72/+76` -- the cell this body is chasing. Survives across turns, like the patrol point.
    remembered_enemy: Option<usize>,
    /// `+84/+88` -- where the target stood the last time `thinkAttack` saw one. `thinkAttack` copies
    /// it into `+72/+76` the moment the target is gone, which is the chase this class has instead of
    /// a walk home.
    last_enemy_seen: Option<usize>,
    /// Which trigger last fired, for the caller's log line and for tests.
    last_trigger: Option<PursuitTrigger>,
    /// KDR-131: the ignore list -- `AssaultEnemyNode`'s set at `+120` (`this+30` dword). The same
    /// life as [`LeafNode`]'s: interrupt `1` adds to it, `4`/`5` and a fresh retake clear it, and
    /// state `8` (`Interrupted`, `sub_5A7430`) pops its FRONT on the way back to `thinkFixed`.
    ignored_targets: [usize; IGNORED_TARGETS_CAP],
    ignored_len: usize,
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

    /// F1.3 волна F (KDR-131): `sub_5B8750(this, NULL)` — тик БЕЗ указателя `done`:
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

    /// KDR-131: the ignore list -- the original's set at `+120`. Same life as [`LeafNode`]'s.
    #[must_use]
    pub fn ignored_targets(&self) -> &[usize] {
        &self.ignored_targets[..self.ignored_len]
    }

    /// KDR-131: put a target into the ignore list (interrupt code `1`, `sub_576700`).
    pub fn push_ignored(&mut self, target: usize) {
        let live = &self.ignored_targets[..self.ignored_len];
        if !live.contains(&target) && self.ignored_len < IGNORED_TARGETS_CAP {
            self.ignored_targets[self.ignored_len] = target;
            self.ignored_len += 1;
        }
    }

    /// KDR-131: clear the list -- `sub_473D30(this+24)` on the codes `4`/`5` and on a fresh retake.
    pub fn clear_ignored(&mut self) {
        self.ignored_len = 0;
    }

    /// KDR-131 волна C: снять ПЕРВЫЙ элемент списка -- `sub_5A7430`'s код-0 ветка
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
    fn pursuit_trigger(&mut self, inputs: &Inputs) -> Option<PursuitTrigger> {
        if inputs.shot_at {
            Some(PursuitTrigger::ShotAt)
        } else if inputs.enemy_reported {
            Some(PursuitTrigger::Reported)
        } else {
            None
        }
    }

    fn enter_pursuit(&mut self, trigger: PursuitTrigger) {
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
    fn tick_fixed(&mut self, inputs: &Inputs) -> bool {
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
    fn tick_look_round(&mut self, inputs: &Inputs) -> bool {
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
    /// KDR-147/D6, аудит §2.2: the half-route IS reproduced now --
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
    /// (`docs/audit/recon-assault-node-round2.md` §4).
    ///
    /// This port cannot take the branch either way: its throw path fires only when the body's ACTIVE
    /// item is already throwable (`sub_516A10(storage, 772)`), which for an AI body is its hands --
    /// the quick-access flag is the player's, and nothing here ever makes a backpack grenade active.
    /// With a grenade in the hands `v79` is `0` and the engine throws unconditionally, which is what
    /// this port already does; the group test only ever decides the case this port cannot reach. See
    /// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
    fn tick_attack(&mut self, inputs: &Inputs) -> bool {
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
                // KDR-131: `sub_473D30(this+24)` runs BEFORE `phase = 1` -- the retake decides on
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
                // KDR-131: BEFORE that, the target goes into the ignore list (`sub_576700`; the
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
    fn tick_pursuit(&mut self, inputs: &Inputs) -> bool {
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
    /// (`docs/audit/recon-assault-node-round2.md` §2), which is what replaced the port's earlier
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
    fn tick_weapon_search(&mut self, inputs: &Inputs) -> bool {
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
    /// (`docs/audit/recon-assault-node-round2.md` §2).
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
    fn tick_weapon_take(&mut self, inputs: &Inputs) -> bool {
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
                        // KDR-131 волна C: код 0 — «pop фронта игнора `+120`»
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

// ---------------------------------------------------------------------------
// KDR-131 волна C: PatrolEnemyNode -- the THIRD class, read whole from the cache
// ---------------------------------------------------------------------------

/// The seven states of `PatrolEnemyNode` plus the port's own [`PatrolState::Stopped`].
///
/// PROVED BY DATA. The dispatcher `sub_59F910` (vtable `0x6960B8` slot 2) is the same
/// `while (handler())` loop as the other two classes, and its case labels are the `|P|` strings:
///
/// ```text
/// 0 sub_5A13D0 thinkPatrol   1 sub_5A00D0 thinkAttack    2 sub_5A2B60 thinkWeaponSearch
/// 3 sub_5A2330 thinkThingTake 4 sub_5A30A0 thinkWeaponTake 5 sub_5A0BB0 thinkCure
/// 6 sub_5A1E80 thinkPursuit
/// ```
///
/// и это НЕ «Fixed с флагом»: семь состояний против шести, НЕТ `thinkLookRound` (и нет
/// idle-счётчика — простаивать патруль не умеет в принципе), НЕТ `thinkReturn2Base` (домой
/// ходить некуда), зато есть лечение союзника, сбор вещей и погоня. Слоты стопа — СВОИ:
/// vtable `0x6960B8` slot 8 = `sub_59FAC0` (`*(this+10) = 7`), slot 7 = `sub_59FB00`
/// (`state == 7 && activity == 0`) — цифра 7, а не 6, потому что 6 у этого класса занята
/// `thinkPursuit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatrolState {
    /// `0` `sub_5A13D0` -- `thinkPatrol`.
    Patrol,
    /// `1` `sub_5A00D0` -- `thinkAttack`.
    Attack,
    /// `2` `sub_5A2B60` -- `thinkWeaponSearch` (бег `0x3A7`, «дошел — выбирает новую»).
    WeaponSearch,
    /// `3` `sub_5A2330` -- `thinkThingTake`: точка сбора, три подбора + нормализация стволов.
    ThingTake,
    /// `4` `sub_5A30A0` -- `thinkWeaponTake` (`sub_5B8460` + `PatrolWeaponComparator`).
    WeaponTake,
    /// `5` `sub_5A0BB0` -- `thinkCure`: лечение раненого союзника.
    Cure,
    /// `6` `sub_5A1E80` -- `thinkPursuit`.
    Pursuit,
    /// `7` — «узел выключен» (`sub_59FAC0`/`sub_59FB00`, vtable `0x6960B8` slots 8/7).
    Stopped,
}

/// KDR-131 волна C: дистанция «пациент в досягаемости лечения» — `sub_5B59FAD0`'s порог
/// в `sub_5A0BB0` (`> 1.5` -> подход, иначе `sub_5B4490(healer, patient)`).
pub const CURE_REACH: f32 = 1.5;

/// Тело [`PatrolEnemyNode`] — третий класс дерева, `ai.txt`-строка `patrol`.
///
/// Поля узла, сверенные по телам `sub_5A13D0`/`sub_5A2330`/`sub_5A0BB0`/`sub_5A1E80`:
///
/// | поле | оригинал | роль |
/// |---|---|---|
/// | [`Self::patrol_target`] | `+80/+84` | ОДНА пара на всё: точка патруля, точка сбора, клетка подхода «подойдем поближе», клетка погони |
/// | [`Self::last_enemy_seen`] | `+92/+96` | где видели врага в последний раз (каждый обработчик с целью) |
/// | [`Self::patient`] | `+56` | кого лечим ([`PatrolState::Cure`]) |
/// | `ignored_targets` | `+100` | ignore-набор `thinkAttack` (`sub_576700(this+25)`, `sub_5B7F10`) |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatrolNode {
    state: PatrolState,
    phase: TurnPhase,
    patrol_target: Option<usize>,
    last_enemy_seen: Option<usize>,
    patient: Option<usize>,
    last_trigger: Option<PursuitTrigger>,
    ignored_targets: [usize; IGNORED_TARGETS_CAP],
    ignored_len: usize,
}

impl Default for PatrolNode {
    fn default() -> Self {
        Self::new()
    }
}

impl PatrolNode {
    /// Узел в [`PatrolState::Patrol`]. `sub_59F2A0` (ctor) обнуляет `+80/+84` — точка
    /// начинается «не здесь», как у [`LeafNode::new`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: PatrolState::Patrol,
            phase: TurnPhase::Clear,
            patrol_target: None,
            last_enemy_seen: None,
            patient: None,
            last_trigger: None,
            ignored_targets: [0; IGNORED_TARGETS_CAP],
            ignored_len: 0,
        }
    }

    #[must_use]
    pub fn state(&self) -> PatrolState {
        self.state
    }

    #[must_use]
    pub fn phase(&self) -> TurnPhase {
        self.phase
    }

    /// Точка `+80/+84` — она же точка патруля, точка сбора и клетка погони (см. доку типа).
    #[must_use]
    pub fn patrol_target(&self) -> Option<usize> {
        self.patrol_target
    }

    pub fn set_patrol_target(&mut self, target: Option<usize>) {
        self.patrol_target = target;
    }

    /// Пациент `+56` — кто лечится руками этого тела.
    #[must_use]
    pub fn patient(&self) -> Option<usize> {
        self.patient
    }

    pub fn set_patient(&mut self, patient: Option<usize>) {
        self.patient = patient;
    }

    /// Кого последним взяли в триггер погони — для consume-проводки и тестов.
    #[must_use]
    pub fn last_trigger(&self) -> Option<PursuitTrigger> {
        self.last_trigger
    }

    /// Place the node in a given state. Для тестов и восстановления сохранённого узла.
    pub fn set_state(&mut self, state: PatrolState) {
        self.state = state;
    }

    /// `sub_59FAC0` — vtable slot 8 этого класса: `*(this+10) = 7`.
    pub fn stop(&mut self) {
        self.state = PatrolState::Stopped;
    }

    /// `sub_59FB00` — vtable slot 7: `state == 7 && activity == 0`.
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == PatrolState::Stopped && !action_busy
    }

    /// F1.3 волна F (KDR-131): `sub_5B8750(this, NULL)` — тик БЕЗ указателя `done`:
    /// пре-гейт пишет в фазу начало ([`TurnPhase::Clear`], `0`) и выходит, автомат не
    /// запускается. Так `sub_5969D0` обслуживает НЕкурсорных детей каждый кадр.
    pub fn tick_null(&mut self) {
        self.phase = TurnPhase::Clear;
    }

    #[must_use]
    pub fn ignored_targets(&self) -> &[usize] {
        &self.ignored_targets[..self.ignored_len]
    }

    /// `sub_576700(this+25)` — push в набор; повтор — no-op, как у `std::set`.
    pub fn push_ignored(&mut self, target: usize) {
        let live = &self.ignored_targets[..self.ignored_len];
        if !live.contains(&target) && self.ignored_len < IGNORED_TARGETS_CAP {
            self.ignored_targets[self.ignored_len] = target;
            self.ignored_len += 1;
        }
    }

    /// `sub_473D30(this+25)` — чистка на кодах `4`/`5` и ретейке.
    pub fn clear_ignored(&mut self) {
        self.ignored_len = 0;
    }

    /// Триггеры погони в порядке тела `thinkPatrol`: «в меня стреляли» (`+76`), затем
    /// «мне сообщили» (`+44`). Хвосты пишут `state = 6` и точку в диске вокруг клетки
    /// триггера; у порта клетку пишет consume-проводка тика (радиус ноль, как у штурмовика).
    fn pursuit_trigger(&mut self, inputs: &Inputs) -> Option<PursuitTrigger> {
        if inputs.shot_at {
            Some(PursuitTrigger::ShotAt)
        } else if inputs.enemy_reported {
            Some(PursuitTrigger::Reported)
        } else {
            None
        }
    }

    fn enter_pursuit(&mut self, trigger: PursuitTrigger) {
        self.last_trigger = Some(trigger);
        self.state = PatrolState::Pursuit;
        self.phase = TurnPhase::Working;
    }

    /// `sub_5A13D0` (`thinkPatrol`) — ветки в порядке тела:
    ///
    /// 1. `sub_5B7900 == 0 && sub_5B77E0(PatrolWC) == 0` — «надо искать пушку!» -> 2;
    /// 1.  `sub_5B7900 == 0 && sub_5B77E0(PatrolWC) == 0` — «надо искать пушку!» -> 2;
    /// 2.  `sub_5B4950`+`sub_5B5240` — «я увидел врага!», рассылка 22.0, -> 1 (`sub_59FD00`
    ///     на этом же проходе — у порта это `attack_chain`'s first-pass выбор клетки);
    /// 3/4. триггеры -> 6 (точку ставит consume-проводка);
    /// 5.  «нужно лечить» -> 5 (пациента даёт мир, [`Inputs::wounded_ally`]);
    /// 6.  `sub_5B85B0` — самолечение (выполняет тик ДО машины);
    /// 7.  `sub_5B57C0(…, 35)` — «увидел оружие/патроны/аптечку» -> 3, точка = клетка;
    /// 8-10. «дошел — новая точка»/«не хватило мувпоинтов»/«идем в заданную точку» —
    ///     ходьбу делает `AiSide::patrol_step`, узел просто держит кадр.
    fn tick_patrol(&mut self, inputs: &Inputs) -> bool {
        if !inputs.has_usable_weapon && !inputs.has_grenade {
            self.state = PatrolState::WeaponSearch;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = PatrolState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.enter_pursuit(trigger);
            return false;
        }
        if inputs.wounded_ally.is_some() && inputs.has_medikit {
            self.patient = inputs.wounded_ally;
            self.state = PatrolState::Cure;
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(site) = inputs.item_site {
            self.patrol_target = Some(site);
            self.state = PatrolState::ThingTake;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            // «не хватило мувпоинтов»: `+36 = 0`, фаза 3.
            self.phase = TurnPhase::Spent;
            return false;
        }
        // «идем в заданную точку» (или «выбирает новую») — ногу делает act.
        self.phase = TurnPhase::Working;
        false
    }

    /// `sub_5A00D0` (`thinkAttack`) — отличия от фиксированного листа:
    ///
    /// * гейт оружия тот же двойной (`5B7900`/`5B77E0`), и он в САМОМ ВЕРХУ;
    /// * цель пропала — не «на базу», а ПОГОНЯ: `+80/+84 = +92/+96`, `state = 6`
    ///   («враг скрылся — преследуем»);
    /// * код `1` («подойдем поближе») ВЕДЁТ: клетка подхода первого живого видимого
    ///   (`55CAA0`) или случайная из диска r6, half-route `sub_530FD0`, бег `0x3A7` —
    ///   у порта это общий [`AiWorld::approach`] с [`half_route`] внутри.
    fn tick_attack(&mut self, inputs: &Inputs) -> bool {
        if !inputs.has_usable_weapon && !inputs.has_grenade {
            self.state = PatrolState::WeaponSearch;
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(hex) = inputs.target_hex {
            self.last_enemy_seen = Some(hex);
        }
        if !inputs.target_found {
            self.patrol_target = self.last_enemy_seen;
            self.state = PatrolState::Pursuit;
            self.phase = TurnPhase::Working;
            return false;
        }
        match inputs.interrupt {
            Interrupt::OutOfMovePoints => {
                self.phase = TurnPhase::Spent;
                false
            }
            Interrupt::Reaction | Interrupt::NewEnemy => {
                self.clear_ignored();
                self.phase = TurnPhase::Started;
                true
            }
            Interrupt::NoLineOfFire => {
                // push в игнор делает `attack_chain` (знает номер сущности). Дальше у
                // оригинала: есть следующий — re-dispatch (return 1, у порта — следующий
                // кадр); нет — ПОДХОД, который делает act тем же кадром.
                if (inputs.next_target.is_some() && inputs.can_act) || inputs.route_available {
                    self.phase = TurnPhase::Working;
                } else {
                    self.phase = TurnPhase::Spent;
                }
                false
            }
            Interrupt::None => {
                if inputs.aimed_at_target {
                    self.state = PatrolState::Attack;
                    true
                } else {
                    self.phase = TurnPhase::Working;
                    false
                }
            }
        }
    }

    /// `sub_5A2B60` (`thinkWeaponSearch`): клетку перечитывает мир каждый кадр
    /// (`sub_5B59A0(me, +80)`), дошёл — `sub_5A4980` пишет 4; нет ни клетки, ни маршрута —
    /// «мне некуда ходить» фазой 3, состояние НЕ меняется (следующий ход переспросит).
    fn tick_weapon_search(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_site_known && inputs.route_available {
            self.state = PatrolState::WeaponTake;
            self.phase = TurnPhase::Working;
        } else if inputs.interrupt != Interrupt::None || !inputs.can_act {
            self.phase = TurnPhase::Spent;
        } else if inputs.weapon_site_known {
            // Клетка есть, маршрут нет — «не хватило мувпоинтов», доигрываем.
            self.phase = TurnPhase::Spent;
        } else {
            // Ни клетки, ни оружия: кадр держится, `act` честно спишет ход (GaveUp).
        }
        false
    }

    /// `sub_5A2330` (`thinkThingTake`) — на точке сбора. Порядок тела: цель -> стоим на
    /// точке (хвост подбора — act) -> триггеры -> пациент -> самолечение (в тике) ->
    /// код 7 -> нечего собирать (`sub_5B57C0 == 0` -> 0) -> ходьба.
    fn tick_thing_take(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = PatrolState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.at_remembered_position {
            // Хвост на точке: `sub_5B6320`+`sub_5B64B0`+`sub_5B6640`+`sub_5B4510` — act;
            // он же переведёт узел в [`PatrolState::Patrol`] (оригинал: `state = 0`).
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.enter_pursuit(trigger);
            return false;
        }
        if inputs.wounded_ally.is_some() && inputs.has_medikit {
            self.patient = inputs.wounded_ally;
            self.state = PatrolState::Cure;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            // Код 7: фаза 3 БЕЗ смены состояния — точка сбора остаётся на следующий ход.
            self.phase = TurnPhase::Spent;
            return false;
        }
        if self.patrol_target.is_none() {
            match inputs.item_site {
                Some(site) => self.patrol_target = Some(site),
                // Нечего собирать: `state = 0`, дальше патрулируем.
                None => self.state = PatrolState::Patrol,
            }
        }
        self.phase = TurnPhase::Working;
        false
    }

    /// `sub_5A0BB0` (`thinkCure`) — лечение раненого союзника. Порядок тела: цель ->
    /// триггеры -> самолечение (в тике) -> «пациент выздоровел / аптечки нет» — снять и
    /// -> 0 -> код 7 -> в досягаемости `sub_5B4490(healer, patient)` и обратно к оружию,
    /// иначе подход (`55CAA0`; у порта — ходьба к клетке пациента, `act`).
    fn tick_cure(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = PatrolState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.enter_pursuit(trigger);
            return false;
        }
        // `+56 == 0 || sub_5B5100(пациент) >= 50 || sub_5B5B70 == 0`: пациент снят.
        // У порта «выздоровел» читается как «мир больше не называет его раненым».
        if inputs.wounded_ally != self.patient || !inputs.has_medikit {
            self.patient = None;
            self.state = PatrolState::Patrol;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
            return false;
        }
        // Лечение или подход — act тем же кадром; узел держит.
        self.phase = TurnPhase::Working;
        false
    }

    /// `sub_5A1E80` (`thinkPursuit`): цель -> 1 (alert 22.0); код 7 -> фаза 3; на точке —
    /// доворот к `+92/+96` у движка, у порта — сразу сдача в 0 («никого не догнал», фасная
    /// нога не воспроизводится — та же условность, что у штурмовой погони); маршрута нет —
    /// точка = своя клетка и re-dispatch.
    fn tick_pursuit(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = PatrolState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
            return false;
        }
        if inputs.at_remembered_position || self.patrol_target.is_none() {
            self.state = PatrolState::Patrol;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.route_available {
            self.phase = TurnPhase::Working;
            false
        } else {
            self.patrol_target = None;
            self.phase = TurnPhase::Working;
            true
        }
    }

    /// Один кадр диспетчера `sub_59F910` — та же петля, что у двух других классов.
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
                PatrolState::Patrol => self.tick_patrol(inputs),
                PatrolState::Attack => self.tick_attack(inputs),
                PatrolState::WeaponSearch => self.tick_weapon_search(inputs),
                PatrolState::ThingTake => self.tick_thing_take(inputs),
                PatrolState::WeaponTake => {
                    // `sub_5A30A0`: `sub_5B8460` успех -> фаза 3 (состояние остаётся),
                    // предмет пропал/не дошёл -> `state = 0`. У порта прибытие и хвост
                    // делает act: он уводит узел в thinkPatrol сразу.
                    if inputs.weapon_taken {
                        self.state = PatrolState::Patrol;
                    } else if inputs.interrupt == Interrupt::OutOfMovePoints {
                        self.phase = TurnPhase::Spent;
                    } else if !inputs.weapon_site_known || !inputs.route_available {
                        self.state = PatrolState::Patrol;
                    }
                    false
                }
                PatrolState::Cure => self.tick_cure(inputs),
                PatrolState::Pursuit => self.tick_pursuit(inputs),
                // `xor al, al; ret 4` — тот же ноль, что у штурмовой «парковки».
                PatrolState::Stopped => false,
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

// ---------------------------------------------------------------------------
// M12: WHERE a leaf stands to shoot from -- the shared `*HexComparator` pipeline
// ---------------------------------------------------------------------------

/// M12: the radius of the candidate square a `FixedEnemyNode` is given, in cells.
///
/// PROVED BY DISASSEMBLER twice over, in the CONSTRUCTOR `sub_59C760` and again in the
/// deserialiser `sub_59CAC0`, so a node built with the level and a node read out of a save get the
/// same disc:
///
/// ```asm
/// ; sub_59C760, FixedEnemyNode::ctor
/// 0x0059c898  mov  eax, [ebx + 0x18]     ; node+24 = the body's entity id
/// 0x0059c8a4  call 0x5b5370              ; ...its CURRENT cell
/// 0x0059c8ae  lea  esi, [ebx + 0x2c]     ; node+44 <- that cell = the POST
/// 0x0059c8cd  lea  eax, [ebx + 0x4c]     ; node+76 = the candidate vector
/// 0x0059c8d1  push 0xa                   ; radius = 10, a real immediate
/// 0x0059c8d4  call 0x5b47d0
///
/// ; sub_59CAC0, the LOAD branch
/// 0x0059cc44  lea  ebx, [edi + 0x2c]     ; &node[+44] -- the post cell (x, y)
/// 0x0059ccb5  lea  eax, [edi + 0x4c]     ; &node[+76] -- the cached candidate list
/// 0x0059ccb8  push eax
/// 0x0059ccb9  push 0xa                   ; the same radius
/// 0x0059ccbb  push ebx
/// 0x0059ccc3  call 0x5b47d0
/// ```
///
/// So the set a fixed body may ever stand on is fixed ONCE, around its POST, and never recomputed:
/// every `thinkBase`/`thinkAttack` pass re-filters this same list. That is the mechanical reason a
/// `fixed` body cannot wander -- not a rule in the comparator.
///
/// **And the POST is the cell the body stands on when its node is built**, which the constructor
/// quoted above settles: `sub_5B5370` is "which cell is this entity on". `level::scene`'s
/// `ai_reposition_route` used to call that an inference for want of a writer of `node+44`; the
/// writer is `0x0059c8ae`.
pub const POST_CANDIDATE_RADIUS: i32 = 10;

/// M12: `sub_5B47D0` -- the raw candidate cells, a disc around `center` of `radius`.
///
/// PROVED BY DISASSEMBLER via the body read whole (`0x5B47D0`, 199 bytes). Three things in it are
/// easy to get wrong and are reproduced literally:
///
/// * **the square is half-open**: `for (x = cx - r; x < cx + r; ++x)` and the same for `y`, so the
///   scan reaches `cx + r - 1` and NEVER `cx + r`. The disc is therefore lopsided by one cell on
///   the high side, which is the original's own asymmetry, not a rounding choice here;
/// * the admission test is a `sqrt` **TRUNCATED TO AN INTEGER FIRST**, `(int)sqrtf(dx*dx + dy*dy)
///   <= r` -- a DISC inside a square scan, not the Chebyshev square the loops suggest, but a disc
///   one whole cell fatter than `sqrt(..) <= r` would draw. PROVED BY DISASSEMBLER, and this is a
///   CORRECTION made 2026-08-09 (`docs/audit/recon-patrol-radius.md` §5): the port used to compare
///   the float against the float, which quietly dropped every cell whose true distance lands in
///   `(r, r+1)`.
///
///   ```asm
///   0x005b4819  cvtdq2ps  xmm0, xmm0
///   0x005b481c  sqrtps    xmm0, xmm0
///   0x005b481f  cvttss2si eax, xmm0     ; <-- the truncation, in an INTEGER register
///   0x005b4823  cmp       eax, edx      ; edx = r
///   0x005b4825  jg        0x5b4872      ; keep while trunc(sqrt(d2)) <= r
///   ```
/// * **passability is not consulted at all.** The only other test is the map bounds. Whether a cell
///   can be stood on or walked to is decided later, by [`keep_reachable`].
///
/// The emission order is x-major ascending then y ascending, which matters because
/// [`pick_best`] keeps the FIRST element as its initial best and ties therefore resolve by scan
/// order.
#[must_use]
pub fn candidate_disc(
    center: (i32, i32),
    radius: i32,
    width: usize,
    height: usize,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if radius <= 0 {
        return out;
    }
    #[expect(
        clippy::cast_possible_wrap,
        reason = "grid dimensions are file-bounded (57x77 on the largest shipped map)"
    )]
    let (width, height) = (width as i32, height as i32);
    for x in (center.0 - radius)..(center.0 + radius) {
        for y in (center.1 - radius)..(center.1 + radius) {
            let (dx, dy) = (center.0 - x, center.1 - y);
            #[expect(
                clippy::cast_precision_loss,
                reason = "the engine's own `(float)(dx*dx + dy*dy)` before `sqrtps`"
            )]
            let root = ((dx * dx + dy * dy) as f32).sqrt();
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the engine's own `cvttss2si` at 0x5B481F -- the truncation IS the rule"
            )]
            let far = root as i32;
            if far <= radius && x >= 0 && x < width && y >= 0 && y < height {
                #[expect(
                    clippy::cast_sign_loss,
                    reason = "both are bounds-checked non-negative in the same condition"
                )]
                out.push((x as usize, y as usize));
            }
        }
    }
    out
}

/// KDR-147/D6, аудит §2.2 (`docs/audit/2026-09-12-ai-inventory-finish.md`): `sub_530FD0` —
/// «половина маршрута», конкретная операция над представлением пути, а не `resize(floor(n/2))`.
///
/// ```text
/// sub_530FD0(&route, begin, begin + floor(n/2)):  erase ГОЛОВЫ вектора, остаётся ceil(n/2)
/// ```
///
/// # Какая половина и куда — решает порядок хранения
///
/// Вызывающий (`Assault::thinkAttack`, «подойдем поближе», interrupt `1`) стирает первую
/// половину ЗАПИСЕЙ ВЕКТОРА. У оригинала построитель пути кладёт в вектор путь
/// **target-first** — это не догадка порта, а порядок, зафиксированный при переносе
/// `PassField::path_to` (`crate::logic::path::PassField::path_to`: «Built target-first (the
/// original's own order), reversed once at the end»). Значит голова вектора — сторона ЦЕЛИ,
/// erase сносит дальнюю от тела половину маршрута, и остаётся ближняя `ceil(n/2)` клеток,
/// связанная с телом: «закрывает полдистанции за ход», идя по СВОИМ клеткам, а не телепортом
/// через первую половину.
///
/// У порта путь хранится в движковом порядке (первый шаг — сосед тела,
/// `path_to` развёрнут при выдаче), поэтому та же операция — оставить первые `ceil(n/2)`
/// шагов: `truncate(n - n/2)`. Приёмка аудита: пути длиной 1..5 — оставшиеся клетки и
/// направление (всегда К цели, последняя клетка — середина исходного маршрута, `n = 1` не
/// режется вовсе).
#[must_use]
pub fn half_route(path: &[usize]) -> Vec<usize> {
    let keep = path.len() - path.len() / 2;
    path[..keep].to_vec()
}

/// M12 (P1-17): `sub_527720` -- an ANGLE priced in move points, WITHOUT the fold
/// [`super::movepoints::turn_cost`] applies.
///
/// PROVED BY DISASSEMBLER, `0x527720`-`0x52775A`, read whole (12 instructions):
///
/// ```asm
/// 0x00527726  movss     xmm0, [ebp + 8]        ; the angle, in radians
/// 0x0052772b  divss     xmm0, [0x703f64]       ; / turn_threshold_radians
/// 0x00527736  cvtps2pd  xmm0, xmm0
/// 0x0052773e  call      [0x6812b8]             ; ceil, in DOUBLE
/// 0x0052774c  cvtpd2ps  xmm0, xmm0
/// 0x00527753  cvttss2si eax, xmm0
/// ```
///
/// # ⚠️ This is NOT [`super::movepoints::turn_cost`], and the difference is the whole point
///
/// `turn_cost` is `sub_527848`, which `fmod`s by `2pi` and folds anything over `pi` back down --
/// so asking IT for a full circle answers `0`, because turning all the way round and not turning at
/// all end up facing the same way. `sub_527720` has neither step: it is a bare `ceil(a / threshold)`
/// and is what `sub_59FD00` calls with a literal `2*pi` to reserve the price of a FULL SWEEP.
/// Reusing `turn_cost` here would silently reserve nothing.
///
/// The `f64` round trip is dropped deliberately and it changes nothing: `f32 -> f64` is exact, and
/// `ceil` of a value this small is an integer that survives the narrowing -- the same argument
/// `turn_cost`'s own doc makes, where it is checked against a golden table.
#[must_use]
pub fn angle_mp(angle: f32, turn_threshold_radians: f32) -> i32 {
    if turn_threshold_radians <= 0.0 {
        // The original divides by zero here and lets `cvttss2si` answer with the x86 "integer
        // indefinite" pattern; `movepoints::turn_cost` carries the same knowing divergence and the
        // same reason (the shipped file says `90.0`, so no live body reaches it).
        return 0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the engine's own `cvttss2si` on a `ceil` result"
    )]
    let mp = (angle / turn_threshold_radians).ceil() as i32;
    mp
}

/// M12 (P1-17): `sub_5B56C0` -- move points turned into a RADIUS IN HEXES, by plain signed
/// division.
///
/// PROVED BY DISASSEMBLER, `0x5B56C0`-`0x5B5734`, read whole. **There is no radius constant
/// anywhere in it** -- not one immediate operand in the body:
///
/// ```asm
/// 0x005b56c7  cmp   edi, 1              ; mp < 1 -> return 0, before anything else
/// 0x005b56eb  call  [eax + 0x14]        ; the entity's PERSON...
/// 0x005b570f  call  [eax + 0x1c]        ; ...or, failing that, its VEHICLE
/// 0x005b56fb  call  0x516510            ; the price of ONE hex, the same snapshot a walk debits
/// 0x005b5704  cdq
/// 0x005b5706  idiv  ecx                 ; SIGNED division, truncating toward zero
/// ```
///
/// So this is [`super::movepoints::hex_budget`]'s own arithmetic with an explicitly supplied
/// balance instead of the live one -- `sub_581A90` and `sub_5B56C0` divide by the identical
/// `sub_516510`. What made the patrol candidate set look undecodable for two recon passes was not
/// this function; it was WHICH balance its caller passes (see [`walk_candidate_radius`]).
///
/// Returns `0` for a zero hex price rather than faulting the way `idiv` would.
#[must_use]
pub const fn mp_radius_hexes(mp: i32, mp_per_hex: i32) -> i32 {
    if mp < 1 || mp_per_hex == 0 {
        return 0;
    }
    mp / mp_per_hex
}

/// The answer of [`walk_candidate_radius`]: how wide the disc is, and whether a shot is still paid
/// for inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkRadius {
    /// The radius handed to [`candidate_disc`]. `<= 0` means the engine builds no disc at all and
    /// the body chooses no cell this turn -- `sub_59FD00`'s `test eax, eax / je` at `0x59FE0D`.
    pub radius: i32,
    /// `sub_59FD00`'s `[ebp-0x1d]`: `true` while the reserve for one shot is still held back,
    /// `false` after the ladder ran out and the reserve was handed back to walk with.
    pub shot_reserved: bool,
}

/// M12 (P1-17): the RESERVE the combat nodes hold back before they turn move points into a walking
/// radius -- `sub_59FD00`'s prologue and its fire-mode ladder.
///
/// PROVED BY DISASSEMBLER, `0x59FD00`-`0x59FDFE`, read in instructions:
///
/// ```asm
/// 0x0059fd3e  mov  [ebp-0x18], 2               ; the ladder's tail: modes 2 then 1...
/// 0x0059fd45  mov  [ebp-0x14], 1               ; ...after the opening mode 0
/// 0x0059fd4c  call 0x5b5280                    ; esi = the body's move points
/// 0x0059fd57  call 0x5b55b0                    ; [ebp-0x24] = one shot, in mode 0
/// 0x0059fd62  mov  dword ptr [esp], 0x40c90fdb ; 6.28318548f = 2*pi   -- READ AS BYTES
/// 0x0059fd69  call 0x527720                    ; a FULL sweep, priced in MP
/// 0x0059fd6e  mov  ecx, [0x703ea4]             ; mps_for_pose_change
/// 0x0059fd74  add  ecx, [ebp-0x24]             ; + the shot
/// 0x0059fd77  sub  esi, eax                    ; MP -= the sweep
/// 0x0059fd79  sub  esi, ecx                    ; MP -= (shot + pose change)
/// 0x0059fd83  call 0x5b56c0                    ; radius = what is LEFT / the price of a hex
/// 0x0059fd8b  test eax, eax / jg 0x59fdfe      ; positive -> the ladder is skipped entirely
/// ```
///
/// **This is the whole finding of `docs/audit/recon-patrol-radius.md`**, and it is what closes the
/// measured `specops` regression: wiring [`HexComparator::patrol_prefers`] onto an unreserved
/// `MP / mp_per_hex` gave a patrolling body a radius big enough to leave the fight, because out of
/// weapon range that predicate prefers the cell FARTHEST from the target. The engine never hands it
/// that much room.
///
/// On the shipped data the fixed part of the reserve is **15 MP**: `turn_angle_for_1mp = 90`, which
/// the loader multiplies by `pi/360` (NOT `pi/180`) into `pi/4`, so `2*pi / (pi/4)` is exactly
/// `8.0` in `f32` and `ceil` leaves `8`; plus `mps_for_pose_change = 7`. **That `8` is a
/// consequence of the DATA, not of the image** -- the built-in default at `0x703F64` is
/// `0x3FC90FDA`, one ULP below `pi/2`, and would have given `ceil 5`. Hence the threshold is a
/// parameter here and nothing is hardcoded.
///
/// # The ladder
///
/// While the radius comes out non-positive the node buys a CHEAPER shot: modes `0` -> `2` -> `1`
/// (`sub_537EF0` divides `mp_to_shot` by `autoshot_mps_factor` for `2` and `snapshot_mps_factor`
/// for `1`). Each rung hands the previous reserve back before subtracting the new one
/// (`0x59FDC1 add esi, [ebp-0x24]`). If all three rungs fail, the shot reserve is dropped outright
/// (`0x59FDF7`) and [`WalkRadius::shot_reserved`] records it, exactly as the engine's `[ebp-0x1d]`
/// does.
///
/// ⚠️ **UNRESOLVED, and the one gate not reproduced:** the loop head re-tests
/// `sub_527160(bodyEntity, targetPoint)` (`0x59FDAC`) and BREAKS OUT of the ladder when it answers
/// non-zero. `sub_527160` is a distance-vs-`damage_falloff` predicate of the same family as
/// `sub_527130` (it loads the cartridge's `+136` at `0x5271FE`) but has not been read to its end,
/// so it is left out rather than guessed. The consequence is bounded and stated: without it the
/// ladder always runs to exhaustion, so this can only price the reserve LOWER than the engine
/// does -- never higher -- and the difference is at most one shot.
///
/// `shot_mp` is the price of one shot on each rung, in the ladder's own order (`mode 0`, `mode 2`,
/// `mode 1`).
#[must_use]
pub fn walk_candidate_radius(
    mp: i32,
    full_turn_mp: i32,
    mps_for_pose_change: i32,
    shot_mp: [i32; 3],
    mp_per_hex: i32,
) -> WalkRadius {
    let mut reserve = shot_mp[0];
    let mut left = mp - full_turn_mp - (mps_for_pose_change + reserve);
    let mut radius = mp_radius_hexes(left, mp_per_hex);
    let mut rung = 0usize;
    while radius <= 0 && rung < 2 {
        // `0x59FDC1 add esi, [ebp-0x24]` -- the PREVIOUS rung's reserve comes back first.
        left += reserve;
        rung += 1;
        reserve = shot_mp[rung];
        left -= reserve;
        radius = mp_radius_hexes(left, mp_per_hex);
    }
    if rung == 2 && radius <= 0 {
        // `0x59FDF7 add esi, [ebp-0x24]` / `0x59FDFA mov byte ptr [ebp-0x1d], 0` -- walk with the
        // whole budget and no shot held back at all.
        left += reserve;
        return WalkRadius {
            radius: mp_radius_hexes(left, mp_per_hex),
            shot_reserved: false,
        };
    }
    WalkRadius {
        radius,
        shot_reserved: true,
    }
}

/// M12: `sub_5B54F0` -- keep only the cells the body can actually get to.
///
/// PROVED BY DISASSEMBLER for the two tests, and the first one is a correction of an earlier
/// reading in this project. The filter keeps a cell when
///
/// ```text
/// basis[56*idx + 12] != -1  &&  (strict == 0 || basis[56*idx + 52] == 0)
/// ```
///
/// **`+12` is the PASS-FIELD DISTANCE, not a floor index.** `sub_55A080` (the wave that
/// `sub_55C270` runs, i.e. this port's [`super::path::PassField`]) opens by writing `-1` into
/// `+12` of every cell and then writes `0` into `+12` of the start cell
/// (`00559D30_sub_559D30.c:56`/`:80` and `0055A080_sub_55A080.c:44`/`:68`). Every call site of this
/// filter runs `sub_55C270(entity, 0, 0, 0)` on the line before, so the test reads "this cell is
/// in the wave the body just flooded" -- i.e. REACHABLE THIS TURN. `docs/audit/recon-hex-comparators.md`
/// records `+12` as "валидный этаж/пол"; that is wrong, and the cell record's real shape is
/// `+0/+4/+8` world point, `+12` wave distance, `+16` property index plus one, `+20..+40` the six
/// edge costs, `+48` the occupant (`sub_55AC80`), `+44`/`+52` unread.
///
/// **`strict` is NOT reproduced and is deliberately a no-op.** Every observed call site passes `1`,
/// so the extra `+52 == 0` test IS active in the original -- but nothing in the corpus writes
/// `+52`, so what it means is unknown and guessing it would invent a rule. Said out loud rather
/// than silently dropped; the parameter is kept so the call sites still record which of them the
/// engine runs strictly.
#[must_use]
pub fn keep_reachable<F>(
    candidates: &[(usize, usize)],
    mut reachable: F,
    strict: bool,
) -> Vec<(usize, usize)>
where
    F: FnMut((usize, usize)) -> bool,
{
    let _ = strict;
    candidates
        .iter()
        .copied()
        .filter(|&cell| reachable(cell))
        .collect()
}

/// M12: `sub_5B48A0` -- the reducer, a hand-written `min_element`.
///
/// PROVED BY DISASSEMBLER (`0x5B48D0`-`0x5B492D`, the call site inside the loop): the predicate is
/// called `comp(this, &candidate[i], &best)` and **`true` means the candidate REPLACES the best**.
/// The initial best is `candidate[0]`, so an empty list has no winner at all (the engine writes
/// `(0, 0)`, which this reports as `None` rather than as the cell `(0, 0)` -- that cell is a real
/// one on every map and returning it would silently send bodies to the map corner).
#[must_use]
pub fn pick_best<T, F>(candidates: &[T], mut better: F) -> Option<T>
where
    T: Copy,
    F: FnMut(T, T) -> bool,
{
    let mut best = *candidates.first()?;
    for &candidate in &candidates[1..] {
        if better(candidate, best) {
            best = candidate;
        }
    }
    Some(best)
}

/// M12: `sub_530F60` -- the distance every `*HexComparator` measures with.
///
/// PROVED BY DISASSEMBLER (`0x530F60`, 52 bytes, read whole):
///
/// ```asm
/// 0x00530f69  movss xmm0, [ecx + 4]     ; b.y
/// 0x00530f6e  movss xmm1, [ecx]         ; b.x
/// 0x00530f72  subss xmm0, [eax + 4]     ; -= a.y
/// 0x00530f77  subss xmm1, [eax]         ; -= a.x
/// 0x00530f83  addss xmm0, xmm1
/// 0x00530f87  sqrtps xmm0, xmm0
/// ```
///
/// **It is PLANAR.** Both operands are three-float points (a cell record's `+0/+4/+8`, a body's
/// world position), and the third component is never touched. A comparator therefore treats a body
/// on the gallery above as being exactly as far away as one on the floor below it.
#[must_use]
pub fn plane_distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    (dx * dx + dy * dy).sqrt()
}

/// M12: the distance `AssaultHexComparator` (`sub_5B31E0`) prefers to stop at.
///
/// PROVED BY DATA: the tail loads it from `0x68B200`, and the four bytes there are
/// `00 00 a0 40` = `5.0f`. A cell at or inside it always beats a cell outside it, and INSIDE it the
/// FARTHER cell wins -- so the value is a stand-off ring the body walks up to, not a target it
/// closes on. See [`HexComparator::assault_standoff`].
///
/// ⚠️ Not the same `5.0` as `AssaultNode`'s shot-at radius, which is a different dword
/// (`0x697C18`) that happens to hold the same bytes.
pub const ASSAULT_STANDOFF: f32 = 5.0;

/// M12 (P1-17): `ai[+416]` -- the fraction of a shot's full damage `AssaultHexComparator` insists
/// on still having left at the cell it picks.
///
/// **`ai[+416]` is `people.txt`'s `ai_min_damage`, divided by 100 -- read, not inferred.**
/// `sub_5193A0` (the `people.txt` row reader) writes the built-in default with
/// `0x005195CF mov dword ptr [ebx + 0x1a0], 0x42480000` (`= 50.0f`, an integer immediate, so not
/// one of the float constants Hex-Rays lies about), overwrites it from the file only when the
/// column exists (`0051B8D0_sub_51B8D0.c:821` resolves the literal `"ai_min_damage"` into
/// `dword_703144`, and the parse is guarded by `if (dword_703144 != 0)`), and finally scales the
/// field at `0x0051A5C7 mulss xmm0, [0x6822EC]`, whose four bytes are `0a d7 23 3c` = `f32(0.01)`.
///
/// ⚠️ **Доказано данными: the shipped `people.txt` has NO `ai_*` column at all** (24 columns, none
/// of them `ai_min_damage`), so `dword_703144` stays zero, the parse is skipped and **every body in
/// the shipped game runs on this default**. `50.0 * f32(0.01)` is exactly `0.5f`. That is why this
/// is a constant here rather than a column of [`super::people`]: adding the column would model a
/// value no shipped row can supply.
///
/// Its sibling `ai[+420]` (default `70`, `0x005195D9 mov dword ptr [ebx + 0x1a4], 0x46`, column
/// `ai_min_accuracy`) belongs to key K3, which is deliberately not reproduced -- see
/// [`HexComparator::assault_prefers`].
pub const AI_MIN_DAMAGE_DEFAULT: f32 = 0.5;

/// KDR-131 хвост (2026-09-21): `ai[+420]` — минимальная точность (в ПРОЦЕНТАХ), ниже
/// которой `sub_5B6130` объявляет позицию негодной (ключ K3). Тот же метод доказательства,
/// что у [`AI_MIN_DAMAGE_DEFAULT`]: встроенный дефолт пишется целочисленным
/// `0x005195D9 mov dword ptr [ebx + 0x1a4], 0x46` (= 70), колонка `ai_min_accuracy`
/// парсером `sub_51B8D0` при наличии; **на поставленном `people.txt` колонок `ai_*` нет**,
/// поэтому каждое тело игры живёт на этом дефолте. Сравнение в `5B6130` — целочисленное:
/// `sub_527930(...) < ai[+420] → false` (шанс попадания в целых процентах против 70).
pub const AI_MIN_ACCURACY_DEFAULT: i32 = 70;

/// M12: which of the four `operator()` bodies to use. They share EVERYTHING else -- one constructor
/// (`sub_5B3110`), one candidate generator, one filter, one reducer -- so the class is the
/// predicate and nothing more.
///
/// This is the finding of `docs/audit/recon-hex-comparators.md` in one type: an AI class's WALKING
/// habit is not a state machine of its own, it is this one enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HexComparatorKind {
    /// `FixedHexComparator` (`sub_5B3880`, vtable installed by `sub_5B30F0`) -- **nearer to my own
    /// point wins**. See [`HexComparator::fixed_prefers`].
    Fixed,
    /// `PatrolHexComparator` (`sub_5B3C10`, vtable installed by `sub_5B31A0`) -- **farther wins, in
    /// both branches**. See [`HexComparator::patrol_prefers`].
    ///
    /// Its candidate set is `sub_59FD00`'s: a [`candidate_disc`] around the body's CURRENT cell,
    /// with the radius of [`walk_candidate_radius`]. **The "angular arithmetic nobody has decoded"
    /// this doc used to warn about was a misreading** -- there is no angle in the set at all, only
    /// the `2*pi` handed to `sub_527720` to price a full sweep out of the walking budget
    /// (`docs/audit/recon-patrol-radius.md`).
    Patrol,
    /// `AssaultHexComparator` (`sub_5B31E0`, vtable installed by `sub_5B30D0`) -- the two decided
    /// keys and then the stand-off at `5.0`. See [`HexComparator::assault_prefers`].
    Assault,
    /// `WalkingTechHexComparator` (`sub_5B4130`, vtable installed by `sub_5B31C0`) -- like
    /// [`Self::Fixed`], plus one branch it has not got. See
    /// [`HexComparator::walking_tech_prefers`].
    ///
    /// Its candidate set is the same [`walk_candidate_radius`] disc as [`Self::Patrol`]'s: six of
    /// the ten callers of `sub_5B56C0` (`sub_5A9000`…`sub_5AC340`) install `sub_5B31C0`, and
    /// `sub_5A5730` repeats `sub_59FD00`'s prologue byte for byte.
    WalkingTech,
}

/// M12 (P1-17): what `AssaultHexComparator` finds in the body's hands, which is what decides WHICH
/// of its keys can speak at all.
///
/// PROVED BY DISASSEMBLER (`sub_5B31E0`, `0x5B3305`-`0x5B34D5`): the class asks
/// `sub_516A10(container, 5)` for the hand slot and then `sub_4FB390` for its type. Type `1` is a
/// firearm and reaches key K2; type `4` is a grenade and reaches key K1; **anything else, an empty
/// hand, or a firearm with no cartridge, leaves every flag at the prologue's zero and falls
/// straight through to the `5.0` tail** (`0x5B3319 je 0x5B3645`). So [`Self::None`] is the
/// engine's own answer for those bodies, not a gap here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AssaultArmament {
    /// Empty hands, an item that is neither firearm nor grenade, or a firearm with nothing loaded.
    None,
    /// Type `1` with a cartridge in it -- key K2 decides, key K1 always ties (`0x5B3397`/`0x5B339B`
    /// write `1` into BOTH K1 slots).
    Firearm {
        /// `R` -- `item[+100] + cartridge[+100]`, the two `basic_damage` columns summed as ints.
        ///
        /// **`+100` IS `basic_damage`, and that is now read rather than inferred.** The recon
        /// report filed it as `[ВЫВ]` (counted back from the proven `+116` = `range`); it is
        /// `[ДИЗ]` as of this pass, on both tables and by the same method `range` was pinned with:
        /// `sub_542F90` resolves the literal `"basic_damage"` into the index pair
        /// `dword_7042AC`/`dword_7042B0` (`00542F90_sub_542F90.c:325`/`:330`), and `sub_5401D0`
        /// consumes exactly that pair at `0x005406A3` into `0x005406DA lea eax, [ebx + 0x64]` --
        /// `0x64` = `100`. The ammunition side matches: `sub_540CE0` resolves `"basic_damage"` into
        /// `dword_7041BC` and `sub_53DE10` stores it at `0x0053E081 lea eax, [esi + 0x64]`.
        /// `sub_537830` (the accessor the comparator calls) is one instruction,
        /// `0x00537830 lea eax, [ecx + 0x64]`.
        damage: i32,
        /// `W` -- the CARTRIDGE's `damage_falloff`, its `+136` as an `f32`.
        ///
        /// **The column name is read, not guessed:** `sub_540CE0` resolves the literal
        /// `"damage_falloff"` into `dword_704254`/`dword_704258`
        /// (`00540CE0_sub_540CE0.c:596`), and `sub_53DE10` consumes that pair at `0x0053E42A` into
        /// `0x0053E466 lea eax, [esi + 0x88]` (`0x88` = `136`) through the FLOAT extractor
        /// `[0x681844]` (`operator>>(float&)`), not the integer one at `[0x68195C]`. This closes
        /// `docs/audit/recon-assault-comparator-mid.md`'s open item "W -- колонка не названа".
        ///
        /// ⚠️ **Доказано данными: on the shipped `ammunition.txt` this is `0` for 58 of the 61
        /// rows.** Only `standart_shot` (`14`), `heavy_shot` (`21`) and `fiery_shot` (`21`) -- the
        /// shotgun shells -- carry a non-zero falloff, and `W == 0.0` forces both K2 flags to `1`
        /// (`0x5B3366 jnp 0x5B34BC`), i.e. a tie. So on the shipped data key K2 changes the chosen
        /// cell for shotgunners and for nobody else. That is the engine's balance, not a shortfall
        /// here, and it is the thing to look at first if this looks like it "does nothing".
        falloff: f32,
    },
    /// Type `4` -- key K1 decides, key K2 never gets a value of its own.
    Grenade {
        /// `sub_527CC0` -- `(float)(strength_base + strength_bonus) / grenade_distance_factor`,
        /// read whole at `0x527CC0`-`0x527CF4`. The shipped `unit_inv.txt` writes the divisor as
        /// `grenade_distance_factor 3.3` and comments it "максимальная дистанция броска гранаты =
        /// strength / GDF" in the file itself.
        throw_distance: f32,
    },
}

/// M12: one built `HexComparator` -- the state `sub_5B3110` snapshots and the predicate reads.
///
/// PROVED BY DISASSEMBLER for the fields (`sub_5B3110`, read whole): `+4` the owner's entity id,
/// `+8` the second entity's, `+12..+20` the owner's WORLD POINT and `+24..+32` the second
/// entity's, both taken through `sub_546990` **once, in the constructor**. The object lives for one
/// `think()` and is rebuilt next time, so neither point moves while the reducer runs -- a candidate
/// is never compared against a target that has since walked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HexComparator {
    owner: [f32; 2],
    target: [f32; 2],
    range: f32,
    armament: AssaultArmament,
    damage_frac: f32,
    damage_fall_off_factor: f32,
}

impl HexComparator {
    /// `sub_5B3110` plus the range block every `operator()` recomputes at its top.
    ///
    /// The assault keys are left disarmed ([`AssaultArmament::None`]), which is the engine's own
    /// behaviour for a body with nothing usable in its hands. A caller that knows the body's
    /// armament adds it with [`Self::with_armament`].
    #[must_use]
    pub fn new(owner: [f32; 2], target: [f32; 2], range: i32) -> Self {
        Self {
            owner,
            target,
            #[expect(
                clippy::cast_precision_loss,
                reason = "the engine's own `(float)v4` on an int range column"
            )]
            range: Self::effective_range(range) as f32,
            armament: AssaultArmament::None,
            damage_frac: AI_MIN_DAMAGE_DEFAULT,
            damage_fall_off_factor: super::unit_inv::DAMAGE_FALL_OFF_FACTOR_DEFAULT,
        }
    }

    /// Arm [`Self::assault_prefers`]'s two decided keys -- what `sub_5B31E0` reads out of the hand
    /// slot and out of `unit_inv.txt` on every single comparison.
    ///
    /// Separate from [`Self::new`] because the three other classes never look at any of it:
    /// `sub_5B3110` is one constructor shared by all four `operator()` bodies, and only the assault
    /// one reaches for the weapon.
    #[must_use]
    pub const fn with_armament(
        mut self,
        armament: AssaultArmament,
        damage_fall_off_factor: f32,
    ) -> Self {
        self.armament = armament;
        self.damage_fall_off_factor = damage_fall_off_factor;
        self
    }

    /// The `if (v4 > 1) --v4;` every one of the four bodies ends its range block with.
    ///
    /// A range of `0` or `1` is left alone; anything else loses exactly one. Split out because it
    /// is the one line of the range block that is shared by all four classes and is trivially
    /// mutable-testable (`>=` instead of `>` would change `1` into `0` and disarm every pistol).
    #[must_use]
    pub const fn effective_range(range: i32) -> i32 {
        if range > 1 {
            range - 1
        } else {
            range
        }
    }

    /// The range a PERSON's comparator computes, before [`Self::effective_range`].
    ///
    /// PROVED BY DISASSEMBLER (`sub_5B3880` head, `0x5B38DD`-`0x5B3912`):
    ///
    /// ```asm
    /// 0x005b38dd  cmp  eax, 1              ; item type == 1 (firearm)
    /// 0x005b38e0  jne  0x5b3914
    /// 0x005b38e4  call 0x538050            ; the cartridge loaded in it (item+24)
    /// 0x005b38e9  test eax, eax
    /// 0x005b38eb  je   0x5b3914            ; NO CARTRIDGE -> the range stays ZERO
    /// 0x005b38f6  call 0x537fb0            ; weapon row's `range`
    /// 0x005b390d  call 0x537fb0            ; cartridge row's `range`
    /// 0x005b3912  add  edi, eax
    /// ```
    ///
    /// Two facts worth keeping:
    ///
    /// * `sub_537FB0` returns `*(this + 29)`, i.e. the row's dword at `+116`, and `+116` is the
    ///   **`range`** column: `sub_5401D0` stores that column through the index pair
    ///   `dword_7042CC`/`dword_7042D0` into `[ebx + 0x74]` (`0x005407a7`), and `sub_542F90` resolves
    ///   that pair from the literal string `"range"` (`00542F90_sub_542F90.c:427`/`:436`). So this
    ///   is `weapons.txt`'s `range` plus `ammunition.txt`'s `range`, not an unknown field.
    /// * **An unloaded gun has range zero, and that is the engine's answer, not a gap here.** The
    ///   `je` above skips the whole sum. A body holding an empty weapon therefore rates every
    ///   candidate cell as out of range, which is reproduced rather than smoothed over.
    ///
    /// ⚠️ The type-`4` branch (a grenade: `v4 = (int)sub_527CC0(item)`, a different formula
    /// entirely) is NOT reproduced -- this port has no throw-range accessor -- so a body whose only
    /// armament is grenades comes through here as range zero.
    #[must_use]
    pub const fn person_range(weapon_range: i32, cartridge_range: Option<i32>) -> i32 {
        match cartridge_range {
            Some(cartridge) => weapon_range + cartridge,
            None => 0,
        }
    }

    /// `true` when `candidate` should replace `best` -- the one call the reducer
    /// ([`pick_best`], `sub_5B48A0`) makes, dispatched to the class's own `operator()`.
    #[must_use]
    pub fn prefers(&self, kind: HexComparatorKind, candidate: [f32; 2], best: [f32; 2]) -> bool {
        match kind {
            HexComparatorKind::Fixed => self.fixed_prefers(candidate, best),
            HexComparatorKind::Patrol => self.patrol_prefers(candidate, best),
            HexComparatorKind::Assault => self.assault_prefers(candidate, best),
            HexComparatorKind::WalkingTech => self.walking_tech_prefers(candidate, best),
        }
    }

    /// `FixedHexComparator::operator()` -- `sub_5B3880`, 784 bytes, read whole.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (range >= dc && db >  range) return true      // candidate can shoot, best cannot
    /// if (dc >  range && range >= db) return false     // best can shoot, candidate cannot
    /// return dist(best, OWNER) > dist(candidate, OWNER)
    /// ```
    ///
    /// The tie-break's direction is PROVED BY DISASSEMBLER at `0x5B3B80`
    /// (`comiss xmm0, [ebp+8]; seta al`, with `xmm0` the best's distance to the owner point and the
    /// stack slot the candidate's): `best > candidate` wins, so **the candidate that is NEARER to
    /// where the body was standing when the comparator was built wins**. That is the whole of
    /// "стационар не сходит с места" -- there is no separate rule for it anywhere else.
    ///
    /// Note both gates use `>=` against the range on one side and `>` on the other, so a candidate
    /// at EXACTLY `range` counts as able to shoot. Reproduced as written.
    #[must_use]
    pub fn fixed_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if self.range >= dc && db > self.range {
            return true;
        }
        if dc > self.range && self.range >= db {
            return false;
        }
        plane_distance(best, self.owner) > plane_distance(candidate, self.owner)
    }

    /// `PatrolHexComparator::operator()` -- `sub_5B3C10`, 1145 bytes, read whole.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (range >= dc && db >  range) return true      // in range beats out of range
    /// if (dc >  range && range >= db) return false
    /// if (dc <= range || db <= range)                  // ...i.e. BOTH in range by now
    ///     return dist(candidate, OWNER) >= dist(best, OWNER)
    /// return dc >= db                                  // both out of range: measured to the TARGET
    /// ```
    ///
    /// # The one thing that is easy to get exactly backwards
    ///
    /// **Both tails compare the candidate against the best, where [`Self::fixed_prefers`] compares
    /// the best against the candidate.** Transcribing either from Hex-Rays without looking at the
    /// operand order inverts one of them, and an inverted predicate still passes a formula test
    /// written from the same misreading. PROVED BY DISASSEMBLER, and the two stack slots are the
    /// scratch the body overwrote its own arguments with:
    ///
    /// ```asm
    /// ; both out of range -- the reference point is [esi+0x18] = this+24 = the TARGET
    /// 0x005b3f8a  mov  eax, [ebp + 8]      ; the CANDIDATE cell...
    /// 0x005b3fa8  fstp dword ptr [ebp + 8] ; ...its distance lands in [ebp+8]
    /// 0x005b3fc6  fstp dword ptr [ebp + 0xc]   ; the BEST's in [ebp+0xc]
    /// 0x005b3fd3  comiss xmm0, [ebp + 0xc] ; xmm0 = the CANDIDATE's
    /// 0x005b3fd9  setae al                 ; -> dist(candidate) >= dist(best)
    ///
    /// ; both in range -- the reference point is [esi+0xc] = this+12 = the OWNER
    /// 0x005b4079  comiss xmm0, [ebp + 0xc] ; same shape, same direction
    /// 0x005b407f  setae al
    /// ```
    ///
    /// against `FixedHexComparator`'s `0x5B3B80 comiss xmm0, [ebp+8]` / `seta`, where `xmm0` holds
    /// the BEST's distance. So a patrolling body prefers the cell FARTHER from where it was
    /// standing, and a fixed one the cell NEARER -- the same pipeline, opposite habits, which is
    /// the whole finding of `docs/audit/recon-hex-comparators.md`.
    ///
    /// ⚠️ `>=` and not `>`: with every candidate equidistant the LAST one scanned wins, where
    /// `fixed`'s strict `>` keeps the FIRST. Reproduced as written.
    #[must_use]
    pub fn patrol_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if self.range >= dc && db > self.range {
            return true;
        }
        if dc > self.range && self.range >= db {
            return false;
        }
        if dc <= self.range || db <= self.range {
            return plane_distance(candidate, self.owner) >= plane_distance(best, self.owner);
        }
        dc >= db
    }

    /// `WalkingTechHexComparator::operator()` -- `sub_5B4130`, 476 bytes, read whole.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (range >= dc && db >  range) return true
    /// if (dc >  range && range >= db) return false
    /// if (dc >  range && db >  range) return db > dc          // BOTH out of range: close in
    /// return dist(best, OWNER) > dist(candidate, OWNER)       // both in range: stay put
    /// ```
    ///
    /// The third branch is what `FixedHexComparator` has NOT got, and it is the whole difference
    /// between the two habits: with nowhere to shoot from, a walking vehicle pulls toward the
    /// target while a fixed guard huddles against its post. PROVED BY DISASSEMBLER:
    ///
    /// ```asm
    /// 0x005b4233  comiss xmm1, xmm0        ; xmm1 = dc, xmm0 = range
    /// 0x005b4236  jbe  0x5b424e            ; dc <= range -> the owner tail
    /// 0x005b4238  comiss xmm2, xmm0        ; xmm2 = db
    /// 0x005b423b  jbe  0x5b424e
    /// 0x005b423f  comiss xmm2, xmm1        ; both out of range...
    /// 0x005b4244  seta al                  ; ...-> db > dc, nearer to the TARGET wins
    /// ...
    /// 0x005b4296  movss xmm0, [edi + 0xc]  ; the tail's reference is this+12 = the OWNER
    /// 0x005b42e1  movss xmm0, [ebp + 0xc]  ; = dist(BEST, owner)
    /// 0x005b42eb  comiss xmm0, [ebp + 8]   ; vs dist(CANDIDATE, owner)
    /// 0x005b42f1  seta al                  ; -> best > candidate, NEARER wins (as `fixed`)
    /// ```
    ///
    /// ⚠️ **`range` here is NOT a weapon's.** This class never touches `sub_516A10(body, 5)` or the
    /// weapon tables at all: its `v4` is slot 7 of the entity (`sub_5B23E0` -> `sub_516690`, the
    /// `tech.txt` row this port already reads through
    /// [`crate::logic::people::TechInfo::as_weapon`]), and nothing in the corpus names that column.
    /// The caller supplies it -- `level::scene::GameScene::ai_weapon_range` -- and calling it a
    /// weapon range is the reading, not a proven name.
    #[must_use]
    pub fn walking_tech_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if self.range >= dc && db > self.range {
            return true;
        }
        if dc > self.range && self.range >= db {
            return false;
        }
        if dc > self.range && db > self.range {
            return db > dc;
        }
        plane_distance(best, self.owner) > plane_distance(candidate, self.owner)
    }

    /// The TAIL of `AssaultHexComparator::operator()` -- `sub_5B31E0`, the block at
    /// `0x5B3645`-`0x5B3695`, read in instructions.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (dc >  5.0 && db >  5.0) return db >  dc     // outside: come closer
    /// if (dc <= 5.0 && db <= 5.0) return db <= dc     // inside: back off
    /// return db > 5.0                                // one of each: the one inside 5.0 wins
    /// ```
    ///
    /// so the ideal cell is **as close to `5.0` as possible FROM BELOW** -- a stand-off, not a
    /// hug. PROVED BY DISASSEMBLER, including which operand is which (Hex-Rays fuses this body's
    /// two 32-bit arguments into one fake `__int64`, so the argument order cannot be read off the
    /// pseudocode at all):
    ///
    /// ```asm
    /// 0x005b3645  movss  xmm0, [0x68b200]  ; 00 00 a0 40 = 5.0f
    /// 0x005b364d  movss  xmm2, [ebp - 0xc] ; v52 = dist(CANDIDATE, target)
    /// 0x005b3655  movss  xmm1, [ebp + 8]   ; = dist(BEST, target)
    /// 0x005b3661  comiss xmm1, xmm2 / seta   ; both > 5.0  -> db > dc
    /// 0x005b367a  comiss xmm1, xmm2 / setbe  ; both <= 5.0 -> db <= dc
    /// 0x005b3689  comiss xmm1, xmm0 / seta   ; one of each -> db > 5.0
    /// ```
    ///
    /// # This is the TAIL, reached only when the keys in front of it tie
    ///
    /// `sub_5B31E0` is lexicographic and [`Self::assault_prefers`] is the whole body. This stays a
    /// separate function because it is the last resort of every path and because its own golden
    /// coverage was written against it directly.
    #[must_use]
    pub fn assault_standoff(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if dc > ASSAULT_STANDOFF && db > ASSAULT_STANDOFF {
            return db > dc;
        }
        if dc <= ASSAULT_STANDOFF && db <= ASSAULT_STANDOFF {
            return db <= dc;
        }
        db > ASSAULT_STANDOFF
    }

    /// M12 (P1-17): `AssaultHexComparator::operator()` -- `sub_5B31E0` whole, `0x5B31E0`-`0x5B369A`,
    /// read in instructions.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    ///
    /// // K1 -- a GRENADE only: "can I even reach from there"
    /// if grenade:
    ///     t = max(throw_distance - 1.0, 1.0)
    ///     if (t > dc) != (t > db) return t > dc
    ///     // otherwise both K2 flags end up equal, whichever way K1 went -> fall to the tail
    ///
    /// // K2 -- a FIREARM only: "is the shot still worth taking from there"
    /// if firearm && W != 0:
    ///     R   = weapon.basic_damage + cartridge.basic_damage
    ///     v(d)= R - d * W / damage_fall_off_factor          // sub_527130
    ///     thr = ai_min_damage * R                            // ai[+416], 0.5 on shipped data
    ///     if (v(dc) > thr) != (v(db) > thr) return v(dc) > thr
    ///
    /// return assault_standoff(candidate, best)               // the 5.0 ring
    /// ```
    ///
    /// **K2 is DAMAGE AT THAT DISTANCE, not "in range / out of range".** `docs/audit/recon-hex-comparators.md`
    /// §12-§13 called it an effective-range test; `sub_527130` is four SSE instructions
    /// (`0x527130`-`0x527157`) and they read `arg1 - arg0 * arg2 / [0x703F0C]`, i.e. base damage
    /// minus the distance falloff. Different question, different answer at every distance between.
    ///
    /// Operand order, which is the thing that inverts silently:
    ///
    /// ```asm
    /// 0x005b3510  comiss xmm0, [ebp - 0xc] / seta   ; xmm0 = t, [ebp-0xc] = dc  -> K1c = t > dc
    /// 0x005b3517  comiss xmm0, [ebp + 8]   / seta   ; [ebp+8] = db              -> K1b = t > db
    /// 0x005b3443  comiss xmm0, xmm1        / seta   ; xmm0 = v(dc), xmm1 = thr  -> K2c
    /// 0x005b3467  comiss xmm0, xmm1        / seta   ; xmm0 = v(db)              -> K2b
    /// 0x005b3538  cmp al, [ebp - 3]  / jne 0x5b368f ; K1c != K1b -> return K1c (al is already it)
    /// 0x005b3544  cmp bl, cl         / je  0x5b3635 ; K2c != K2b -> return K2c
    /// ```
    ///
    /// Both arguments are overwritten with their own distances before any of this
    /// (`0x5B32E8 fstp dword ptr [ebp + 8]`), which is why the argument order cannot be read off
    /// the pseudocode at all -- the same trap [`Self::assault_standoff`] documents.
    ///
    /// # ⚠️ Key K3 is NOT reproduced, and that is NOT a divergence -- it is unreachable in the
    /// ORIGINAL
    ///
    /// K3 ("hit chance at least `ai[+420]`", `sub_527930`) is computed **only when the two K2 flags
    /// DISAGREE**: `0x5B3470 cmp byte ptr [ebp-1], cl` / `0x5B3473 je 0x5B34C4` skips the whole
    /// block when they are equal. K3 is COMPARED **only when the two K2 flags AGREE**:
    /// `0x5B3544 cmp bl, cl` / `0x5B3546 je 0x5B3635`, and `bl`/`cl` are reloaded from those very
    /// slots at `0x5B3532`/`0x5B3535`. The two sets do not intersect, so on every path that reaches
    /// `cmp bh, [ebp-6]` both K3 flags are still the prologue's zero, and on every path where they
    /// are not, the function has already returned. `sub_527930` is called twice per comparison and
    /// its result is discarded every time. Almost certainly a bug in 1.64 (the guard reads as if it
    /// meant to be `==`), and for the port it means K3 costs nothing to leave out.
    ///
    /// 🟢 The standing project warning that `sub_527930` is `__usercall` with an `edi` mix-up is
    /// **false and is retracted here**: its prologue is `55 8bec 83ec2c`, it reads only `[ebp+8]`,
    /// `[ebp+0xc]` and `[ebp+0x10]`, its exits are bare `ret`, and the call site cleans 24 bytes for
    /// two calls (`0x5B3492 add esp, 0x18`) -- an ordinary `__cdecl` with three stack arguments.
    /// The registers in the Hex-Rays signature are fiction. Nothing needed to be carried from it
    /// anyway.
    ///
    /// # ⚠️ The vehicle branch is deliberately not reproduced, because it CRASHES the original
    ///
    /// `0x5B3557` (no person in the entity) runs the same shape off `tech.txt`'s `+132`/`+172` and
    /// calls `sub_5B23E0` twice with `ecx` explicitly zeroed (`0x5B35F2` and `0x5B3611`, bytes
    /// `33c9` at both), which dereferences `*(int*)0x0C`. An `AssaultTechEnemyNode` that reaches a
    /// reposition therefore takes an access violation in 1.64. This port answers
    /// [`AssaultArmament::None`] for a vehicle and falls to the tail; the crash is recorded in
    /// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md` as a lead, not reproduced.
    #[must_use]
    pub fn assault_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        match self.armament {
            AssaultArmament::Grenade { throw_distance } => {
                // `0x5B34F4 subss` then `0x5B3509 cmovbe` -- `max(throw - 1.0, 1.0)`.
                let reach = (throw_distance - 1.0).max(1.0);
                let key_candidate = reach > dc;
                let key_best = reach > db;
                if key_candidate != key_best {
                    return key_candidate;
                }
                // Both in reach: `0x5B3529` sets both K2 flags to `1`. Neither in reach: both stay
                // at the prologue's `0`. Either way K2 ties and the tail decides.
            }
            AssaultArmament::Firearm { damage, falloff } => {
                // `0x5B335B ucomiss` against `[0x682C0C]` (bytes `00 00 00 00`): a cartridge with
                // no falloff forces BOTH K2 flags to `1`, so K2 ties. 58 of the 61 shipped
                // cartridges are in that group.
                if falloff != 0.0 {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "the engine's own `cvtdq2ps` on the summed int damage"
                    )]
                    let full = damage as f32;
                    let threshold = self.damage_frac * full;
                    // `sub_527130`: `R - d * W / damage_fall_off_factor`.
                    let left =
                        |distance: f32| full - distance * falloff / self.damage_fall_off_factor;
                    let key_candidate = left(dc) > threshold;
                    let key_best = left(db) > threshold;
                    if key_candidate != key_best {
                        return key_candidate;
                    }
                }
            }
            // Empty hands, an unloaded gun or an item of any other type: every flag stays at the
            // prologue's zero and `0x5B3319 je 0x5B3645` goes straight to the tail.
            AssaultArmament::None => {}
        }
        self.assault_standoff(candidate, best)
    }
}

// ---------------------------------------------------------------------------
// CivilianNode -- the machine behind `randomNPC(<n>)`, and it is neither leaf
// ---------------------------------------------------------------------------

/// M12 (P1-12): the states of `CivilianNode::tick` (`sub_59A760`, vtable `0x6953CC` slot 2).
///
/// PROVED BY DISASSEMBLER. The dispatcher is a real `switch` over the node's `+8`:
///
/// ```asm
/// 0x0059a7d9  cmp eax, 0xA
/// 0x0059a7dc  ja  0x59a7ef                    ; the default arm -- see the trap below
/// 0x0059a7de  jmp dword ptr [eax*4 + 0x59a8ac]
/// ```
///
/// and the eleven dwords at `0x59A8AC`, read out of the image, are the eleven targets below.
///
/// # ⚠️ The trap this port deliberately does NOT reproduce
///
/// The `default` arm jumps to the same `test bl, bl / jne` the handlers land on, and `bl` was
/// initialised to `1`. **Any state above `10` therefore spins inside `tick` forever** -- and
/// `sub_59ADE0` (vtable slot 8, "switch this node off") writes exactly `11`. That is a contract on
/// the OWNER: stop ticking a node the moment `sub_59AE40` (slot 7) answers "finished". The owner
/// here is [`super::ai_turn::AiSide`], which asks the same question before it enters the machine,
/// so [`CivilianState::Finished`] leaves the loop instead of hanging the game.
///
/// # What is NOT a state, and what is
///
/// * **`0` is not walking.** It is the per-tick decision handler; the walking lives in `3`, `4`
///   and `8`. The port's earlier note had this backwards.
/// * **Case `10` IS represented, since M12 wave 2.** An earlier revision of this doc left it out
///   on the reading that its only entry was a pickup off the ground; it is not. The branch that
///   writes `10` iterates the body's OWN container (`sub_520630(sub_538050(body), .., 8, 2)`),
///   which is a RELOAD, and this port has one. See [`CivilianNode::tick_ammo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CivilianState {
    /// `0` `sub_598EB0` -- the root decision. Alarm -> `6`/`4`, pending pause -> `2`, an idle
    /// budget over `3` -> `8`/`6`, otherwise `1`.
    Root,
    /// `1` -- inline in the dispatcher: `*a2 = 1`, state back to `0`, fraction `1.0`. The turn is
    /// played out.
    Done,
    /// `2` `sub_599AF0` -- count the pause down.
    Wait,
    /// `3` `sub_599020` -- take the point out of `CheckPoints` and walk to it.
    GoToPoint,
    /// `4` `sub_5993A0` -- **run away** along the vector stored when the body was shot.
    Flee,
    /// `5` `sub_598A00` -- arrival: turn onto the point's facing, and arm the pause if the point
    /// asked for one.
    Arrived,
    /// `6` `sub_598550` -- an ARMED civilian shoots back at a faction in its own hostile mask.
    Engage,
    /// `7` `sub_599CB0` -- say something about the objects within `1.0` of the body.
    Comment,
    /// `8` `sub_599B30` -- 40% to walk to the nearest "point of interest" instead of a route point.
    GoToInterest,
    /// `9` `sub_599EA0` -- weapon and ammunition.
    Ammo,
    /// `10` -- inline in the dispatcher: the cooldown gate `9` leaves behind after a reload.
    ///
    /// PROVED BY DISASSEMBLER (`0x0059a85b movss xmm0, [0x70D960] / comiss xmm0, [esi+0x18] /
    /// jbe`): while the clock has not passed the node's `+24`, the tick ends here (and, uniquely
    /// among the eleven arms, `*a2` is not written at all); once it has, the state goes back to
    /// `9` and the switch is re-entered in the SAME tick.
    ReloadCooldown,
    /// `11` -- `sub_59ADE0` wrote it: the node is switched off. NOT a case of the switch; see the
    /// type doc's trap.
    Finished,
}

/// What `CivilianNode::tick` asked the world to do this frame, for the caller to report.
///
/// The node performs its actions THROUGH [`CivilianWorld`] rather than returning them, because
/// several of its states branch on whether the action succeeded (state `3` retries up to six times
/// with a freshly drawn point each time). This is only the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CivilianAct {
    /// A `MoveActivity` (`sub_5AD870`, mask `0x27`) was queued -- states `3`, `4` and `8`.
    Walk,
    /// A `RotateActivity` (`sub_5AE170`, mask `3`) was queued -- state `5`.
    Turn,
    /// An attack activity (`sub_5AE2E0`) was queued at that body -- state `6`.
    Shoot(usize),
    /// KDR-131 волна D: лежащий ствол взят в руки — охота state `9` (`sub_599EA0`, else).
    TakeWeapon,
}

/// The seams `CivilianNode` needs from a running level, already bound to ONE body.
///
/// This is deliberately not [`super::ai_turn::Sensed`]: the civilian machine asks its questions
/// **in the middle of** its handlers and branches on the answers (state `3` builds up to six
/// routes in one tick, state `4` up to seven cells), so a snapshot taken before the tick could not
/// express it. [`super::ai_turn::AiSide`] adapts a `dyn AiWorld` plus a body index onto this.
pub trait CivilianWorld {
    /// `sub_510C20(n)` -- a uniform integer over `[0, n - 1]`.
    fn roll_int(&mut self, n: u32) -> u32;
    /// `sub_510BE0()` -- a uniform real over `[0, 1]`, closed at the top (see
    /// [`super::rng::Lehmer::next_f32`]).
    fn roll_real(&mut self) -> f32;
    /// `sub_5B5370` -- the cell this body stands on.
    fn here(&self) -> Option<usize>;
    /// `CheckPoints` slot 3 -- the point the body is currently walking to.
    fn point(&mut self) -> Option<super::checkpoints::CheckPoint>;
    /// `CheckPoints` slot 5 (plus slots 4 and 6, which a circle never needs) -- move on to the next
    /// point. For `CircleCheckPoints` that is a fresh draw, `sub_523EF0`.
    fn next_point(&mut self);
    /// `sub_55C2E0` + `sub_5AD870(..., 0x27)` -- route to `cell` and queue the walk. `false` is the
    /// engine's empty route, which is what makes every retry loop in this machine turn over.
    ///
    /// All three walking states (`3`, `4`, `8`) pass the same mask `0x27`, which is NOT the enemy
    /// classes' `0x3A7` ([`super::activity::MASK_MOVE`]): a civilian's walk lacks the
    /// `0x200`/`0x100`/`0x80` decorators. What those switch on has not been read, and this port's
    /// mover reads no move mask at all, so the difference is recorded here rather than carried as a
    /// constant nothing consumes.
    fn walk_to(&mut self, cell: usize) -> bool;
    /// `sub_5AE170(body, facing, 3)` -- queue the turn onto a route point's own heading.
    fn turn_to(&mut self, facing: f32) -> bool;
    /// `sub_5993A0`'s `(*(vtbl + 12))(character)` -- the scalar it tests `>= 2` and then uses as a
    /// distance IN CELLS. See [`CivilianNode::tick_flee`] for why this port feeds it move points.
    fn range(&self) -> i32;
    /// `sub_5B23E0(sub_516680(character))` -- the scalar `sub_598EB0` tests `> 3`.
    fn wander_budget(&self) -> i32;
    /// `sub_597BA0` -- "is there a type-8 (mode 1) item to be had". Decides `6` against `4` on the
    /// alarm path and whether being shot raises the alarm flag at all.
    fn weapon_nearby(&self) -> bool;
    /// `sub_516A10(character, 1) != 0 && sub_538050(it) != 0` -- a category-`1` item with a
    /// non-empty stack, i.e. a loaded weapon in hand.
    fn loaded_weapon(&self) -> bool;
    /// `sub_516A10(character, 1) != 0` alone -- a weapon in the hands, EMPTY OR NOT.
    ///
    /// The two questions are one `if`/`else` in `sub_599EA0` and they select different branches:
    /// a weapon with rounds sends the node home (`0`), a weapon without them makes it reload, and
    /// no weapon at all sends it hunting. Answering this with [`Self::loaded_weapon`] collapses
    /// the middle branch out of existence, which is what the port did before M12 wave 2.
    fn has_weapon(&self) -> bool;
    /// `sub_599EA0`'s middle branch -- **reload the weapon in the hands from the body's own
    /// stacks**, and the state `10` cooldown afterwards is what makes it cost a turn.
    ///
    /// This is NOT a pickup off the ground, which is the reading that kept it unported: the
    /// iterator is `sub_520630(sub_538050(body), .., 8, 2)`, opened on the body's OWN container,
    /// and the item it accepts is the one whose type matches the weapon's ammunition type
    /// (`sub_537860(weapon) == sub_537850(item)`). Either the whole stack goes in
    /// (`sub_538050(item) <= sub_537F70(weapon)`, i.e. it does not overfill the magazine) or a
    /// magazine's worth is split off it. `false` when nothing matched, which drops the node into
    /// the same tail the "no weapon at all" branch ends on.
    fn reload(&mut self) -> bool;
    /// `sub_545F70(entity->graphHuman(), 1 | 2)` -- **the frightened civilian RUNS**.
    ///
    /// PROVED BY DISASSEMBLER, and it corrects a reading this file carried until M12 wave 2. The
    /// call was recorded as "a pose whose argument has not been shown to mean anything this port
    /// models"; it is [`super::movepoints::set_gait`], which the port has had since M5.8:
    ///
    /// ```asm
    /// 0x00598ae7  push 1                 ; sub_598AB0, "somebody hit me"
    /// 0x00598aeb  call dword ptr [edx + 0x10]
    /// 0x00598af0  call 0x545f70          ;   -> gait = 1 = RUN
    /// 0x00598f39  push 2                 ; sub_598EB0, +40 has counted down to zero
    /// 0x00598f3d  call dword ptr [edx + 0x10]
    /// 0x00598f42  call 0x545f70          ;   -> gait = 2 = WALK
    /// ```
    ///
    /// (The `push` belongs to `sub_545F70`, which is `ret 4`; the vtable call between them takes
    /// no argument and only fetches the `GraphHuman`. Hex-Rays agrees -- `sub_545F70(v7, 1)`.)
    /// The same `sub_545F70` is what the engine's three posture buttons (`sub_5731D0`,
    /// `sub_573240`, `sub_5732F0`) call, and `1` is running there too.
    ///
    /// ⇒ being shot does not put a civilian into a special animation. It makes it **run for ten
    /// ticks and then go back to walking**, at the port's own [`super::movepoints::mp_per_hex`]
    /// price for a run.
    fn set_gait(&mut self, gait: Gait);
    /// The body scan of `sub_598550`: the first entity whose faction byte (`sub_516670`) intersects
    /// `factions` and which `sub_528330` says can be shot at from here.
    fn hostile_in_sight(&self, factions: u32) -> Option<usize>;
    /// `sub_5AE2E0(..., 0x17087, ...)` -- queue the shot.
    fn shoot(&mut self, target: usize) -> bool;
    /// `my position - his position`, the vector state `4` runs along.
    fn away_from(&self, target: usize) -> Option<[f32; 3]>;
    /// `sub_5993A0`'s projection: this body's own cell in world XY, plus `range * direction`, back
    /// through `sub_40E9F0`. `None` when the result leaves the map or lands on a blocked cell.
    fn flee_cell(&self, away: [f32; 3], range: i32) -> Option<usize>;
    /// The same test for the fallback's `(dx, dy)` offset FROM THE CURRENT CELL.
    fn cell_offset(&self, dx: i32, dy: i32) -> Option<usize>;
    /// `sub_5B59A0` -- the cell of the nearest object of type `7`, the "point of interest" state `8`
    /// walks to.
    fn interest_cell(&mut self) -> Option<usize>;
    /// KDR-131 волна D: взять ПЕРВЫЙ ДОСТИЖИМЫЙ лежащий ствол В РУКИ — охота за оружием
    /// ветки «оружия нет вовсе» (`sub_599EA0`, else): скан тип-8/режим-1, проверка
    /// достижимости `sub_527F80(1, entity, item, 3, ...)` и `sub_516F50(container, 3, item)`.
    /// Цены MP у тела `sub_599EA0` нет. `false` — оружия в пределах досягаемости нет.
    fn take_ground_weapon(&mut self) -> bool;
}

/// How many ticks the frightened pose is held after a hit -- `0x00598ad9 mov [edi+0x28], 0xA`.
pub const CIVILIAN_SCARED_TICKS: i32 = 10;

/// `sub_5993A0`'s own budget gate: below this the state gives the turn straight back.
///
/// `0x005993e1 cmp eax, 2 / jl`. ⚠️ That the scalar is MOVE POINTS is a **conclusion, not a
/// proof**: the very same number is used ten instructions later as a distance in cells, which
/// reads just as well as a speed. See [`CivilianWorld::range`].
pub const CIVILIAN_FLEE_MIN_RANGE: i32 = 2;

/// `sub_598EB0`'s own gate on doing anything at all this tick: `sub_5B23E0(...) > 3`.
pub const CIVILIAN_IDLE_MIN_BUDGET: i32 = 3;

/// The chance state `8` takes the walk to a point of interest.
///
/// PROVED BY DISASSEMBLER: `0x00599bce comiss xmm0, dword ptr [0x6849d8] / ja`, and the four bytes
/// at `0x6849D8` are `cd cc cc 3e` = `0x3ECCCCCD`. A draw strictly ABOVE it refuses, so the branch
/// is taken 40% of the time. Written as the bit pattern rather than as `0.4` because the two are
/// not the same `f32` and the comparison is `<=`.
pub const CIVILIAN_INTEREST_CHANCE: f32 = f32::from_bits(0x3ECC_CCCD);

/// M12 (P1-12): `CivilianNode` -- `sub_59A760` and the nine handlers it dispatches to.
///
/// The field names are the serialiser's (`sub_597F40` writes `+60, +40, +56, +36, +32, +20, +8,
/// +12, +16` and then the `CheckPoints` object, which is what proves which fields are state and
/// which are scratch).
///
/// # What this port leaves out, and why -- all of it recorded rather than invented
///
/// * **The reply fields `+12`/`+16`/`+20`/`+24` and the epilogue `sub_59A0E0` that pumps them.**
///   Re-checked in M12 wave 2 by reading every access to those four offsets across all sixteen
///   functions of the class: `+12`, `+16` and `+20` are written by states `0`, `1`, `2` and `5`,
///   by `sub_598AB0` (`+12 = 1`, `+20 = 3`) and by `sub_599750` (the same pair), and they are read
///   by **`sub_59A0E0` and nothing else**. `sub_59A0E0` in turn does one thing: count `+20` down
///   and re-arm `+24` from `(*(vtbl + 24))(bodyData->+16, 6 | 9)`. So the whole subsystem exists
///   to time SPEECH (`sub_544D00`), and two separate things are missing before it could be ported
///   -- an utterance sink, and the meaning of that accessor, which is **UNRESOLVED** (it returns
///   an absolute time; `FixedNPCNode`'s `sub_59A9B0` uses index `9` of it the same way). Porting
///   the counters without either would add node state nothing reads, which is the exact defect
///   `docs/06-spec-driven-porting.md` exists to stop.
/// * **State `7`'s body, `sub_599CB0`** -- for the same reason, plus a second one: it needs the
///   set of level objects within `1.0` of the body, and this port has no index of the engine's
///   typed objects at all (the same gap that makes [`CivilianWorld::interest_cell`] answer `None`
///   in the live game). The transition it performs (back to `0`) IS ported.
/// * **The noise event, `sub_599750`** -- observer id `6`. Its radius was re-measured this wave
///   and is now proved rather than paraphrased: `0x005997cc movss xmm0, [0x682ac4] / comiss xmm0,
///   xmm2 / jbe`, and the four bytes at `0x682AC4` are `00 00 c8 42` = `100.0`. That is compared
///   against a SQUARED distance, so the radius is **10.0 world units**. It is not ported because
///   the handler's entire body is `+20 = 3; +12 = 1` -- the reply fields above. A civilian that
///   hears a shot next to it does not flee, does not change state and does not even look round;
///   it starts talking. With no utterance sink the handler would be a no-op with a caller.
/// * **The "no weapon at all" branch of state `9`** (`sub_516A10(character, 2047)` and the
///   type-8/mode-1 scan `sub_527F80` accepts). That one IS a hunt for something lying about, and
///   this port has no ground-item subsystem; the engine's own "found nothing" outcome (state `8`)
///   is what runs. The recon report also flags its "stay in `9`" tail as a possible in-tick loop
///   that must be checked on live data before it is copied, which this port therefore does not
///   copy.
/// * **The length of the state `10` cooldown.** The gate itself is ported; the value it waits for
///   comes from the same unidentified accessor, index `8`. See [`CivilianNode::tick_reload_wait`].
///
/// # What M12 wave 2 ADDED, having disproved the reason it was missing
///
/// * **The frightened gait** -- `sub_545F70(.., 1)` on a hit and `(.., 2)` ten ticks later. This
///   was recorded as an unmodelled "pose"; it is [`super::movepoints::set_gait`], which the port
///   has had since M5.8. See [`CivilianWorld::set_gait`] for the instruction stream.
/// * **The reload half of state `9` and the state `10` that follows it** -- recorded as a pickup
///   off the ground, which is the OTHER branch. See [`CivilianWorld::reload`].
///
/// # ⚠️ There is no authorial safety net on this class
///
/// The engine prints a Russian log line at every state change of its nine COMBAT nodes
/// (`crates/kdgame/recon/AI-STATE-LOG-STRINGS.md`) and **not one** for the civilian ones. Every
/// transition below was read off the instruction stream with nothing to check it against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CivilianNode {
    /// `+8`.
    state: CivilianState,
    /// `+36` -- how many more ticks of pause are owed. Armed only by state `5`, and only when the
    /// route point asked for it ([`super::checkpoints::CheckPoint::wait`]).
    wait_counter: i32,
    /// `+40` -- ticks of frightened pose left. See the type doc: counted, not shown.
    scared_ticks: i32,
    /// `+32` -- "something hit me since my last tick".
    alarmed: bool,
    /// `+56` -- the FACTION CODES this body has fallen out with, or-ed together
    /// (`super::turn::Side::code`: player `4`, enemy `2`, civilian `8`). Empty until something
    /// shoots this body: a civilian has no other sense at all.
    hostile_factions: u32,
    /// `+44/+48/+52` -- the direction AWAY from whatever last hit the body. Scratch in the
    /// original too: `sub_597F40` does not serialise it.
    away: [f32; 3],
    /// What the last tick queued, for the caller's report. Not a field of the original.
    last_act: Option<CivilianAct>,
}

impl Default for CivilianNode {
    fn default() -> Self {
        Self::new()
    }
}

impl CivilianNode {
    /// A node parked in [`CivilianState::Root`], with nothing to be angry about.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: CivilianState::Root,
            wait_counter: 0,
            scared_ticks: 0,
            alarmed: false,
            hostile_factions: 0,
            away: [0.0; 3],
            last_act: None,
        }
    }

    #[must_use]
    pub fn state(&self) -> CivilianState {
        self.state
    }

    /// `+56` -- see the field's own doc.
    #[must_use]
    pub fn hostile_factions(&self) -> u32 {
        self.hostile_factions
    }

    /// `+40`.
    #[must_use]
    pub fn scared_ticks(&self) -> i32 {
        self.scared_ticks
    }

    /// `+36`.
    #[must_use]
    pub fn wait_counter(&self) -> i32 {
        self.wait_counter
    }

    /// What the last [`Self::tick`] queued on the world.
    #[must_use]
    pub fn last_act(&self) -> Option<CivilianAct> {
        self.last_act
    }

    /// Place the node in a given state. For tests and for a caller restoring a saved node -- the
    /// original's own serialiser (`sub_597F40`) reads `+8` straight out of the stream.
    pub fn set_state(&mut self, state: CivilianState) {
        self.state = state;
    }

    /// `sub_59ADE0` -- vtable slot 8: `*(this + 8) = 11`, then ask slot 7.
    pub fn stop(&mut self) {
        self.state = CivilianState::Finished;
    }

    /// `sub_59AE40` -- vtable slot 7: `*(this + 8) == 11 && *(this + 64) == 0`. The second term is
    /// the activity slot, which lives in the scene here, so the caller passes it in.
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == CivilianState::Finished && !action_busy
    }

    /// `sub_598AB0` -- event `5` of the observer `sub_59AD60`: **something hit ME**.
    ///
    /// PROVED BY DISASSEMBLER (`0x598abf..0x598b2e`), and it is the ONLY sense this class has.
    /// There is no handler for a neighbour dying, for seeing an enemy, or for anybody else's
    /// alarm; an enemy enters a civilian's world exclusively by shooting it. The caller must not
    /// invent the other three.
    ///
    /// `attacker` is `None` when the engine's `a2` is null -- then the pose and the counter still
    /// run and nothing else does.
    ///
    /// The engine's first act is to check that the victim is this body (`sub_59C750(a3)` against
    /// `+60`) and return otherwise; here the caller has already resolved the node, so the check is
    /// its job.
    pub fn on_hit(&mut self, world: &mut dyn CivilianWorld, attacker: Option<CivilianAttacker>) {
        self.scared_ticks = CIVILIAN_SCARED_TICKS;
        // `0x00598ad9 mov [edi+0x28], 0xA` and then `sub_545F70(graphHuman, 1)` -- and note the
        // order the engine writes them in: the counter is armed and the gait is set BEFORE the
        // attacker is even looked at, so a hit from nobody (`a2 == nullptr`, an explosion with no
        // owner) still makes the body run.
        world.set_gait(Gait::Run);
        // The reply fields `+12 = 1` / `+20 = 3` are the only other writes here -- see the type
        // doc for why they are not carried.
        let Some(attacker) = attacker else {
            return;
        };
        self.hostile_factions |= attacker.faction;
        // `if (!sub_597BA0(this)) *(this+32) = 1` -- the alarm is raised only when there is NO
        // weapon to be had, which is what sends the body to state `4` (run) rather than `6`
        // (shoot back) on the next tick.
        if !attacker.weapon_nearby {
            self.alarmed = true;
        }
        self.away = attacker.away;
    }

    /// `case 0` -- `sub_598EB0`, the per-tick decision. NOT the walking state.
    fn tick_root(&mut self, world: &mut dyn CivilianWorld) -> bool {
        // `*(this+16) = *(this+12); *(this+12) = 0` -- parking the reply mode. Not ported.
        if self.alarmed {
            // `2 * sub_597BA0(this) + 4`: a weapon within reach means shoot back, otherwise run.
            let armed = world.weapon_nearby();
            self.alarmed = false;
            self.state = if armed {
                CivilianState::Engage
            } else {
                CivilianState::Flee
            };
            return true;
        }
        if self.wait_counter > 0 {
            self.state = CivilianState::Wait;
            return true;
        }
        // `0x00598f24 test ecx, ecx / je` -- the counter is only touched when it is non-zero, and
        // the walk is restored on the tick it REACHES zero, not on every tick after it.
        if self.scared_ticks != 0 {
            self.scared_ticks -= 1;
            if self.scared_ticks <= 0 {
                world.set_gait(Gait::Walk);
            }
        }
        if world.wander_budget() > CIVILIAN_IDLE_MIN_BUDGET {
            // `2 * (*(this+56) == 0) + 6`: nobody to be angry at means go for a walk.
            self.state = if self.hostile_factions == 0 {
                CivilianState::GoToInterest
            } else {
                CivilianState::Engage
            };
            return true;
        }
        self.state = CivilianState::Done;
        false
    }

    /// `case 2` -- `sub_599AF0`. Always re-dispatches.
    fn tick_wait(&mut self) -> bool {
        self.wait_counter -= 1;
        self.state = if self.wait_counter > 0 {
            CivilianState::Done
        } else {
            // ...and `*(this+16) = 0`, the parked reply mode, which this port does not carry.
            CivilianState::Root
        };
        true
    }

    /// `case 3` -- `sub_599020`: walk to the current route point, retrying with fresh points.
    ///
    /// The retry structure is the engine's and is worth spelling out, because it is where
    /// `randomNPC(<n>)`'s wandering actually happens:
    ///
    /// ```text
    /// attempts = sub_510C20(6) + 1                 -- 1..6
    /// repeat attempts times:
    ///     point = CheckPoints slot 3               -- the CURRENT point, not a new one
    ///     route = sub_55C2E0(body, point)
    ///     if route non-empty and the cell is not blocked: state = 5, queue the walk, done
    ///     repeat sub_510C20(11) times:             -- 0..10 times, so a retry may re-use the
    ///         CheckPoints slot 5                   --   same point
    /// state = 1
    /// ```
    ///
    /// Always answers "do not re-dispatch" (`return 0`), whichever way it went.
    fn tick_go_to_point(&mut self, world: &mut dyn CivilianWorld) -> bool {
        let attempts = world.roll_int(6) + 1;
        for _ in 0..attempts {
            if let Some(point) = world.point() {
                if world.walk_to(point.cell) {
                    self.last_act = Some(CivilianAct::Walk);
                    self.state = CivilianState::Arrived;
                    return false;
                }
            }
            let redraws = world.roll_int(11);
            for _ in 0..redraws {
                world.next_point();
            }
        }
        self.state = CivilianState::Done;
        false
    }

    /// `case 4` -- `sub_5993A0`: **run away**, and the ONLY numeric budget test in the class.
    ///
    /// ⚠️ This is NOT [`super::ai_turn::Mood::Fleeing`] and must never be merged with it.
    /// `sub_5834E0` (`StrategyDetail::UsualPanicSelector`) forces `normal` when
    /// `sub_516670(body) == 8`, and `super::turn::Side::Civilian.code()` IS `8`, so **a civilian
    /// never enters the panic table at all** -- no morale roll, no endurance counter, no driver
    /// swap. Running away is this state, and its direction is the vector stored when the body was
    /// shot, not "away from whatever I can see".
    ///
    /// The order of the random draws in the fallback is the engine's, `int, int, real, real`, and
    /// the offset is measured from the CURRENT cell -- unlike
    /// [`super::checkpoints::CirclePoints::draw`], which looks almost identical and measures from
    /// the spawn cell and draws a fifth value for the facing. Two look-alike idioms, two
    /// generators; sharing one implementation between them would desynchronise both.
    fn tick_flee(&mut self, world: &mut dyn CivilianWorld) -> bool {
        let range = world.range();
        if range < CIVILIAN_FLEE_MIN_RANGE {
            self.state = CivilianState::Done;
            return true;
        }
        // `1.0 / sqrt(x*x + y*y + z*z)`, written back into the node's own field.
        let length = (self.away[0] * self.away[0]
            + self.away[1] * self.away[1]
            + self.away[2] * self.away[2])
            .sqrt();
        if length > 0.0 {
            for axis in &mut self.away {
                *axis /= length;
            }
            if let Some(cell) = world.flee_cell(self.away, range) {
                if world.walk_to(cell) {
                    self.last_act = Some(CivilianAct::Walk);
                    self.state = CivilianState::Done;
                    return false;
                }
            }
        }
        // A zero-length vector divides by zero in the original and reaches the same fallback with
        // NaNs, which no cell test can accept. Skipping the projection is this port's guard, not a
        // behaviour of its own.
        let attempts = world.roll_int(6) + 1;
        for _ in 0..attempts {
            let dx = i32::try_from(world.roll_int(11)).unwrap_or(0) + range;
            let dy = i32::try_from(world.roll_int(11)).unwrap_or(0) + range;
            let dx = if world.roll_real() > 0.5 { -dx } else { dx };
            let dy = if world.roll_real() > 0.5 { -dy } else { dy };
            if let Some(cell) = world.cell_offset(dx, dy) {
                if world.walk_to(cell) {
                    self.last_act = Some(CivilianAct::Walk);
                    self.state = CivilianState::Done;
                    return false;
                }
            }
        }
        self.state = CivilianState::Done;
        true
    }

    /// `case 5` -- `sub_598A00`: arrival, and the one place a pause is ever armed.
    fn tick_arrived(&mut self, world: &mut dyn CivilianWorld) -> bool {
        let Some(point) = world.point() else {
            self.state = CivilianState::Root;
            return true;
        };
        if world.here() != Some(point.cell) {
            self.state = CivilianState::Root;
            return true;
        }
        if world.turn_to(point.facing_radians) {
            self.last_act = Some(CivilianAct::Turn);
        }
        self.state = CivilianState::Done;
        if point.wait {
            // `sub_510C20(5) + 1` -- ONE draw written to both `+36` and `+20`, plus `+16 = 2`.
            // Only the pause counter survives into this port; see the type doc.
            self.wait_counter = i32::try_from(world.roll_int(5)).unwrap_or(0) + 1;
        }
        false
    }

    /// `case 6` -- `sub_598550`: an armed civilian shoots, and then runs.
    ///
    /// Note the destination: on a successful shot the state becomes `4`, not `6` again. The engine
    /// makes an armed civilian fire ONE activity and then leave along the same away-vector an
    /// unarmed one would have used, which is why this state feeds `+44/+48/+52` too.
    fn tick_engage(&mut self, world: &mut dyn CivilianWorld) -> bool {
        if !world.loaded_weapon() {
            self.state = CivilianState::Ammo;
            return true;
        }
        if let Some(target) = world.hostile_in_sight(self.hostile_factions) {
            self.state = CivilianState::Flee;
            if let Some(away) = world.away_from(target) {
                self.away = away;
            }
            if world.shoot(target) {
                self.last_act = Some(CivilianAct::Shoot(target));
            }
            return false;
        }
        self.state = CivilianState::GoToInterest;
        false
    }

    /// `case 8` -- `sub_599B30`: 40% to walk to the nearest point of interest, otherwise back to
    /// the route.
    ///
    /// The two calls are in this order and the `&&` short-circuits, so the draw is only made when
    /// there IS somewhere to go. That matters for the random stream and is kept.
    fn tick_go_to_interest(&mut self, world: &mut dyn CivilianWorld) -> bool {
        if let Some(cell) = world.interest_cell() {
            if world.roll_real() <= CIVILIAN_INTEREST_CHANCE && world.walk_to(cell) {
                self.last_act = Some(CivilianAct::Walk);
                self.state = CivilianState::Comment;
                return false;
            }
        }
        self.state = CivilianState::GoToPoint;
        true
    }

    /// `case 9` -- `sub_599EA0`: the weapon check, **the reload**, and the tail.
    ///
    /// The engine's three outcomes, in its own order:
    ///
    /// ```text
    /// weapon = sub_516A10(character, 1)            -- category 1, i.e. "in the hands"
    /// if weapon and sub_538050(weapon) != 0:   state = 0,  return 1   -- loaded, nothing to do
    /// if weapon:                                                     -- present but EMPTY
    ///     for item in container(character, type 8, mode 2):          -- MY OWN stacks
    ///         if sub_537860(weapon) == sub_537850(item):
    ///             load it whole, or split a magazine's worth off it
    ///             state = 10, +24 = cooldown,  return 0              -- the turn ends here
    /// else:                                                          -- no weapon at all
    ///     stow ANY active item into the backpack (sub_516A10(.., 2047) + 51F670/516F50(.., 7))
    ///     first REACHABLE ground weapon -> into the HANDS, state stays 9, return 1
    ///     ... nothing found: state = 8,  return 1
    /// state = 8,  return 1
    /// ```
    ///
    /// **The middle branch is a RELOAD**, which is why it is here now and was not before: the
    /// iterator is opened on `sub_538050(body)` -- the body's own container -- not on the level,
    /// and this port has had [`super::carried::reload`] since M11. The branch that really does
    /// search the ground is the `else`, ported at KDR-131 волна D on the wave-A ground scan.
    ///
    /// The reload branch returns `0`: it does NOT re-dispatch, so a civilian that reloads spends
    /// the rest of its frame doing nothing. The hunt branch returns `1` and STAYS in state `9` --
    /// the same-tick re-dispatch the engine does; the taken weapon makes the next pass read
    /// "armed", so the loop terminates (and [`MAX_STEPS_PER_FRAME`] guards the rest).
    fn tick_ammo(&mut self, world: &mut dyn CivilianWorld) -> bool {
        if world.loaded_weapon() {
            self.state = CivilianState::Root;
            return true;
        }
        if world.has_weapon() {
            if world.reload() {
                self.state = CivilianState::ReloadCooldown;
                return false;
            }
            self.state = CivilianState::GoToInterest;
            return true;
        }
        // Ветки «оружия нет вовсе»: любой активный предмет — в рюкзак (в порту пустые руки
        // и так не мешают; активного не-оружия машина не носит), затем первый достижимый
        // лежащий ствол — В РУКИ, состояние `9` сохраняется до следующего прохода.
        if world.take_ground_weapon() {
            self.last_act = Some(CivilianAct::TakeWeapon);
            self.state = CivilianState::Ammo;
            return true;
        }
        self.state = CivilianState::GoToInterest;
        true
    }

    /// `case 10` -- inline in `sub_59A760`: the cooldown a reload leaves behind.
    ///
    /// ```asm
    /// 0x0059a85b  movss  xmm0, dword ptr [0x70d960]   ; the game clock
    /// 0x0059a862  comiss xmm0, dword ptr [esi + 0x18] ; the node's +24
    /// 0x0059a866  jbe    <epilogue>                   ; not yet -- end the tick
    ///             mov    dword ptr [esi + 8], 9       ; expired -- back to 9, same tick
    /// ```
    ///
    /// ⚠️ **This port does not wait, and that is a divergence, not a reading.** `+24` is written
    /// only from `(*(vtbl + 24))(bodyData->+16, 8)`, an accessor whose meaning is UNRESOLVED (see
    /// the type doc); with no value for it there is no honest deadline to compare a clock against,
    /// so the gate is left permanently open and the wait costs the single tick the transition
    /// itself costs. That is the engine's own FLOOR -- `sub_599EA0` ends its tick before this
    /// state is ever entered -- and never more. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    fn tick_reload_wait(&mut self) -> bool {
        self.state = CivilianState::Ammo;
        true
    }

    /// One frame -- `sub_59A760`.
    ///
    /// `action_busy` is the engine's `+64` (its own activity slot): non-zero and the switch is not
    /// entered at all, `*a2 = 0`, `0.0`. `in_combat` is the `sub_5C3800` gate, which this class
    /// asks in exactly the same place the two combat leaves do -- and with the same UNRESOLVED
    /// polarity (54 callers, `*(dword_7112EC + 16) == 0`, no runtime capture). The port commits to
    /// one reading everywhere rather than letting two classes disagree.
    pub fn tick(
        &mut self,
        world: &mut dyn CivilianWorld,
        action_busy: bool,
        in_combat: bool,
    ) -> Ticked {
        self.last_act = None;
        if action_busy {
            return Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0,
            };
        }
        if !in_combat {
            return Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0,
            };
        }

        let mut steps: u32 = 0;
        let mut spent = false;
        loop {
            if steps >= MAX_STEPS_PER_FRAME {
                break;
            }
            steps += 1;

            let again = match self.state {
                CivilianState::Root => self.tick_root(world),
                CivilianState::Done => {
                    // Inline in the dispatcher: `*a2 = 1`, `+12 = +16`, `+8 = 0`, fraction `1.0`.
                    self.state = CivilianState::Root;
                    spent = true;
                    break;
                }
                CivilianState::Wait => self.tick_wait(),
                CivilianState::GoToPoint => self.tick_go_to_point(world),
                CivilianState::Flee => self.tick_flee(world),
                CivilianState::Arrived => self.tick_arrived(world),
                CivilianState::Engage => self.tick_engage(world),
                // `sub_599CB0` says something and returns to `0`. The utterance is not ported (see
                // the type doc); the transition is the whole of the rest of it.
                CivilianState::Comment => {
                    self.state = CivilianState::Root;
                    true
                }
                CivilianState::GoToInterest => self.tick_go_to_interest(world),
                CivilianState::Ammo => self.tick_ammo(world),
                CivilianState::ReloadCooldown => self.tick_reload_wait(),
                // The engine's `default` arm spins here forever. See [`CivilianState`].
                CivilianState::Finished => break,
            };
            if !again {
                break;
            }
        }

        Ticked {
            fraction: if spent { 1.0 } else { 0.0 },
            turn_spent: spent,
            steps,
        }
    }
}

/// Who shot this civilian, in the terms [`CivilianNode::on_hit`] stores.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CivilianAttacker {
    /// `sub_516670(attacker)` -- the faction byte, or-ed into the node's `+56`.
    pub faction: u32,
    /// `my position - his position`.
    pub away: [f32; 3],
    /// `sub_597BA0(this)` evaluated at the moment of the hit -- see
    /// [`CivilianWorld::weapon_nearby`].
    pub weapon_nearby: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(f: impl FnOnce(&mut Inputs)) -> Inputs {
        let mut i = Inputs::default();
        f(&mut i);
        i
    }

    #[test]
    fn pre_gate_blocks_everything() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.previous_action_busy = true;
            i.in_combat = true;
            i.target_found = true;
        });
        let result = node.tick(&ins);
        assert_eq!(
            result,
            Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0
            }
        );
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn combat_gate_both_sides() {
        let mut node = LeafNode::new();
        let ins_out = inputs(|_| {});
        let result_out = node.tick(&ins_out);
        assert_eq!(
            result_out,
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0
            }
        );
        assert_eq!(node.state(), State::Base);

        let mut node2 = LeafNode::new();
        let ins_in = inputs(|i| i.in_combat = true);
        let result_in = node2.tick(&ins_in);
        assert!(result_in.steps >= 1);
    }

    #[test]
    fn gate_order() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.previous_action_busy = true;
            i.in_combat = false;
        });
        let result = node.tick(&ins);
        assert_eq!(result.fraction, 0.0);
        assert_ne!(result.fraction, 1.0);
    }

    #[test]
    fn fraction_is_binary() {
        let mut node = LeafNode::new();
        let ins1 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = true;
        });
        let r1 = node.tick(&ins1);
        assert!(
            r1.fraction.to_bits() == 0.0_f32.to_bits()
                || r1.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node2 = LeafNode::new();
        let ins2 = inputs(|_| {});
        let r2 = node2.tick(&ins2);
        assert!(
            r2.fraction.to_bits() == 0.0_f32.to_bits()
                || r2.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node3 = LeafNode::new();
        let ins3 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
        });
        let r3 = node3.tick(&ins3);
        assert!(
            r3.fraction.to_bits() == 0.0_f32.to_bits()
                || r3.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node4 = LeafNode::new();
        let ins4 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            // KDR-131: the state-7 arm is fed by the ITEM cell, not by an enemy memory.
            i.kit_site = Some(77);
        });
        let r4 = node4.tick(&ins4);
        assert!(
            r4.fraction.to_bits() == 0.0_f32.to_bits()
                || r4.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node5 = LeafNode::new();
        let ins5 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.kit_site = Some(77);
        });
        node5.set_state(State::KitTake);
        let r5 = node5.tick(&ins5);
        assert!(
            r5.fraction.to_bits() == 0.0_f32.to_bits()
                || r5.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node6 = LeafNode::new();
        let ins6 = inputs(|i| {
            i.in_combat = true;
            i.can_act = false;
        });
        let r6 = node6.tick(&ins6);
        assert!(
            r6.fraction.to_bits() == 0.0_f32.to_bits()
                || r6.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node7 = LeafNode::new();
        let ins7 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
        });
        let r7 = node7.tick(&ins7);
        assert!(
            r7.fraction.to_bits() == 0.0_f32.to_bits()
                || r7.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node8 = LeafNode::new();
        let ins8 = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
            i.at_home = false;
            i.route_available = true;
        });
        node8.set_state(State::Return2Base);
        let r8 = node8.tick(&ins8);
        assert!(
            r8.fraction.to_bits() == 0.0_f32.to_bits()
                || r8.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node9 = LeafNode::new();
        let ins9 = inputs(|i| {
            i.in_combat = true;
            i.weapon_site_known = false;
            i.can_act = true;
            i.interrupt = Interrupt::None;
        });
        node9.set_state(State::WeaponSearch);
        let r9 = node9.tick(&ins9);
        assert!(
            r9.fraction.to_bits() == 0.0_f32.to_bits()
                || r9.fraction.to_bits() == 1.0_f32.to_bits()
        );

        let mut node10 = LeafNode::new();
        let ins10 = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = false;
            i.weapon_site_known = true;
            i.route_available = true;
            i.interrupt = Interrupt::None;
        });
        node10.set_state(State::WeaponTake);
        let r10 = node10.tick(&ins10);
        assert!(
            r10.fraction.to_bits() == 0.0_f32.to_bits()
                || r10.fraction.to_bits() == 1.0_f32.to_bits()
        );
    }

    #[test]
    fn transitions_from_base() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponSearch);
    }

    #[test]
    fn base_to_attack() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Attack);
    }

    #[test]
    fn base_to_kit_take() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            // KDR-131: `sub_5B8840(this+64)` -- the item cell, not an enemy memory. The state's
            // own log strings name a medkit; see [`State::KitTake`].
            i.kit_site = Some(77);
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::KitTake);
        assert_eq!(node.kit_target(), Some(77));
    }

    #[test]
    fn base_to_look_round() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
        });
        for _ in 0..RETRY_LIMIT {
            node.tick(&ins);
        }
        assert_eq!(node.state(), State::LookRound);
    }

    /// M9: an unarmed VEHICLE does not go looking for a gun -- no tech node class has a
    /// `thinkWeaponSearch` state. Held against an unarmed PERSON on the same inputs, who does.
    ///
    /// This is the live `r4` finding: every vehicle failed the inventory weapon test, went to
    /// `WeaponSearch` and never came out, so not one of the five moved all battle.
    #[test]
    fn an_unarmed_vehicle_carries_on_instead_of_hunting_for_a_weapon() {
        let make = |tech: bool| {
            inputs(|i| {
                i.in_combat = true;
                i.has_usable_weapon = false;
                i.target_found = false;
                i.remembered_enemy_position = false;
                i.can_act = true;
                i.tech = tech;
            })
        };

        let mut vehicle = LeafNode::new();
        vehicle.tick(&make(true));
        assert_ne!(
            vehicle.state(),
            State::WeaponSearch,
            "a tech node has no weapon-search state at all"
        );
        assert_eq!(vehicle.state(), State::Base);

        let mut person = LeafNode::new();
        person.tick(&make(false));
        assert_eq!(
            person.state(),
            State::WeaponSearch,
            "an unarmed PERSON still hunts -- otherwise this test proves nothing"
        );
    }

    /// The same rule inside `thinkAttack`: a vehicle whose gun stops being usable does not divert
    /// into a weapon hunt.
    #[test]
    fn a_vehicle_in_attack_never_diverts_into_a_weapon_hunt() {
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
            i.target_found = true;
            i.can_act = true;
            i.tech = true;
        });
        let mut vehicle = LeafNode::new();
        vehicle.set_state(State::Attack);
        vehicle.tick(&ins);
        assert_ne!(vehicle.state(), State::WeaponSearch);
    }

    /// M9: a patrolling leaf never sweeps -- `PatrolEnemyNode`'s dispatcher (`sub_59F910`) has no
    /// `thinkLookRound` at all, so the idle counter that belongs to `FixedEnemyNode` must not run
    /// for it. Held against the fixed body right beside it, which DOES sweep on the same inputs.
    #[test]
    fn a_patrolling_leaf_never_falls_into_the_look_round_sweep() {
        let make = |patrols: bool| {
            inputs(|i| {
                i.in_combat = true;
                i.has_usable_weapon = true;
                i.target_found = false;
                i.remembered_enemy_position = false;
                i.can_act = true;
                i.patrols = patrols;
            })
        };

        let mut patrol = LeafNode::new();
        let patrolling = make(true);
        for _ in 0..3 * RETRY_LIMIT {
            patrol.tick(&patrolling);
            assert_eq!(
                patrol.state(),
                State::Base,
                "a patrol leaf left thinkPatrol"
            );
        }
        assert_eq!(patrol.retries(), 0, "the idle counter must not run at all");

        let mut fixed = LeafNode::new();
        let standing = make(false);
        for _ in 0..RETRY_LIMIT {
            fixed.tick(&standing);
        }
        assert_eq!(
            fixed.state(),
            State::LookRound,
            "the fixed leaf still sweeps -- otherwise this test proves nothing"
        );
    }

    /// The exact turn the sweep starts on -- `sub_59D950`'s `++counter >= 3`, which the port used
    /// to read as `counter >= 3` and so idled one turn too many.
    ///
    /// Kills the mutant both ways: the first two ticks MUST leave the body in `Base` having spent
    /// its turn on nothing, and the third MUST be the sweep, with the turn still going.
    #[test]
    fn the_body_idles_exactly_two_turns_and_sweeps_on_the_third() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
            // Without this the exit check declares every turn spent regardless of the phase, and
            // the sweep turn would be indistinguishable from the two idle ones.
            i.can_act = true;
        });

        for turn in 1..=2 {
            let ticked = node.tick(&ins);
            assert_eq!(node.state(), State::Base, "idle turn {turn} left Base");
            assert!(ticked.turn_spent, "idle turn {turn} did not end the turn");
            assert_eq!(node.retries(), turn, "idle turn {turn} miscounted");
        }

        let ticked = node.tick(&ins);
        assert_eq!(node.state(), State::LookRound);
        // "пора оборачиваться" sets `+12 = 2`: the turn CONTINUES into the sweep, it is not spent.
        assert!(!ticked.turn_spent);
        // `+56 = 0` -- the counter is cleared as the sweep is entered.
        assert_eq!(node.retries(), 0);
    }

    #[test]
    fn base_else_branch() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn look_round_to_attack() {
        let mut node = LeafNode::new();
        node.set_state(State::LookRound);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.target_found = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Attack);
    }

    #[test]
    fn look_round_to_base() {
        let mut node = LeafNode::new();
        node.set_state(State::LookRound);
        node.look_step = LOOK_STEPS;
        let ins = inputs(|i| {
            i.in_combat = true;
            i.target_found = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn look_round_else_branch() {
        let mut node = LeafNode::new();
        node.set_state(State::LookRound);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.target_found = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::LookRound);
    }

    #[test]
    fn attack_to_weapon_search() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponSearch);
    }

    #[test]
    fn attack_to_return() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
    }

    /// M8.1 replaced this test's claim outright, having read `sub_59CEB0` to the end.
    ///
    /// An interrupt in `thinkAttack` changes the PHASE and never the state. Two earlier readings
    /// are both refuted below by name: `LookRound` (M7's first guess) and `Return2Base` (M7's
    /// review, which read the note but not the body).
    #[test]
    fn out_of_move_points_ends_the_turn_and_leaves_the_node_attacking() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = false;
            i.interrupt = Interrupt::OutOfMovePoints;
        });
        let ticked = node.tick(&ins);

        // Code `7`: "закончились мувпоинты" -- the turn is spent...
        assert!(ticked.turn_spent);
        assert_eq!(ticked.fraction, 1.0);
        // ...and the body is still attacking, ready to carry on next turn.
        assert_eq!(node.state(), State::Attack);
        // Both rejected readings, each named so a regression to either one fails here.
        assert_ne!(node.state(), State::Return2Base);
        assert_ne!(node.state(), State::LookRound);
    }

    /// Codes `4`/`5` retake the turn from the top: phase back to `Started`, state untouched.
    #[test]
    fn a_reaction_retakes_the_turn_rather_than_ending_it() {
        for code in [Interrupt::Reaction, Interrupt::NewEnemy] {
            let mut node = LeafNode::new();
            node.set_state(State::Attack);
            let ins = inputs(|i| {
                i.in_combat = true;
                i.can_act = true;
                i.has_usable_weapon = true;
                i.target_found = true;
                i.aimed_at_target = false;
                i.interrupt = code;
            });
            let ticked = node.tick(&ins);

            assert_eq!(
                node.state(),
                State::Attack,
                "{code:?} must not move the state"
            );
            // `Started` is NOT a spent phase, so the node keeps the turn -- the opposite of code 7.
            assert!(!ticked.turn_spent, "{code:?} must not end the turn");
            assert_eq!(ticked.fraction, 0.0);
        }
    }

    /// The one path to `Return2Base`: no target at all ("врагов нет - на базу").
    #[test]
    fn only_a_missing_target_sends_attack_home() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.interrupt = Interrupt::None;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
    }

    #[test]
    fn attack_stays() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Attack);
    }

    #[test]
    fn return_to_base_at_home() {
        let mut node = LeafNode::new();
        node.set_state(State::Return2Base);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.at_home = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn return_to_base_else_branch() {
        let mut node = LeafNode::new();
        node.set_state(State::Return2Base);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.at_home = false;
            i.can_act = true;
            i.interrupt = Interrupt::None;
            i.route_available = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
    }

    #[test]
    fn return_to_base_no_route() {
        let mut node = LeafNode::new();
        node.set_state(State::Return2Base);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.at_home = false;
            i.can_act = true;
            i.interrupt = Interrupt::None;
            i.route_available = false;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
    }

    #[test]
    fn weapon_search_to_take() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponSearch);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_site_known = true;
            i.route_available = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponTake);
    }

    #[test]
    fn weapon_search_else_branch() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponSearch);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_site_known = false;
            i.can_act = true;
            i.interrupt = Interrupt::None;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponSearch);
    }

    #[test]
    fn weapon_take_to_return() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponTake);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = true;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
    }

    #[test]
    fn weapon_take_else_branch() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponTake);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = false;
            i.weapon_site_known = true;
            i.route_available = true;
            i.interrupt = Interrupt::None;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::WeaponTake);
    }

    #[test]
    fn weapon_take_no_route_or_site() {
        let mut node = LeafNode::new();
        node.set_state(State::WeaponTake);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = false;
            i.weapon_site_known = false;
            i.route_available = true;
            i.interrupt = Interrupt::None;
        });
        node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);

        let mut node2 = LeafNode::new();
        node2.set_state(State::WeaponTake);
        let ins2 = inputs(|i| {
            i.in_combat = true;
            i.weapon_taken = false;
            i.weapon_site_known = true;
            i.route_available = false;
            i.interrupt = Interrupt::None;
        });
        node2.tick(&ins2);
        assert_eq!(node2.state(), State::Return2Base);
    }

    #[test]
    fn only_attack_keeps_spinning() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = true;
        });
        let result = node.tick(&ins);
        assert!(result.steps > 1);

        for state in [
            State::Base,
            State::LookRound,
            State::Return2Base,
            State::WeaponSearch,
            State::WeaponTake,
        ] {
            let mut n = LeafNode::new();
            n.set_state(state);
            let r = n.tick(&inputs(|i| {
                i.in_combat = true;
                i.has_usable_weapon = true;
                i.target_found = true;
                i.aimed_at_target = true;
                i.weapon_site_known = true;
                i.route_available = true;
                i.at_home = true;
                i.weapon_taken = true;
            }));
            assert_eq!(r.steps, 1, "state {state:?} should stop after one step");
        }
    }

    #[test]
    fn max_steps_per_frame_stops() {
        let mut node = LeafNode::new();
        node.set_state(State::Attack);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.aimed_at_target = true;
        });
        let result = node.tick(&ins);
        assert_eq!(result.steps, MAX_STEPS_PER_FRAME);
    }

    #[test]
    fn kit_take_exits_immediately() {
        let mut node = LeafNode::new();
        node.set_state(State::KitTake);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.sub_machine_finished = true;
        });
        let result = node.tick(&ins);
        assert_eq!(node.state(), State::Return2Base);
        assert_eq!(result.steps, 1);

        let mut node2 = LeafNode::new();
        node2.set_state(State::KitTake);
        let ins2 = inputs(|i| {
            i.in_combat = true;
            i.sub_machine_finished = false;
        });
        let result2 = node2.tick(&ins2);
        assert_eq!(node2.state(), State::KitTake);
        assert_eq!(result2.steps, 1);
    }

    #[test]
    fn retry_counter() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.remembered_enemy_position = false;
        });
        node.tick(&ins);
        assert_eq!(node.retries(), 1);
        node.tick(&ins);
        assert_eq!(node.retries(), 2);
        // The third tick is the sweep itself (`++counter >= 3`), not a third idle turn: the
        // counter never reaches `RETRY_LIMIT` as a stored value, it is cleared on the way in.
        node.tick(&ins);
        assert_eq!(node.state(), State::LookRound);
        assert_eq!(node.retries(), 0);
    }

    #[test]
    fn look_round_steps() {
        let mut node = LeafNode::new();
        node.set_state(State::LookRound);
        let ins = inputs(|i| {
            i.in_combat = true;
            i.target_found = false;
        });
        // Three ticks, two of them advancing the sweep: 0 -> 1 -> 2, and the reading of `2` ends
        // it. A fourth tick would mean a four-step sweep, which the recovered field does not do.
        node.tick(&ins);
        assert_eq!(node.look_step(), 1);
        assert_eq!(node.state(), State::LookRound);
        node.tick(&ins);
        assert_eq!(node.look_step(), 2);
        assert_eq!(
            node.state(),
            State::LookRound,
            "step 2 is reached, not yet read"
        );
        node.tick(&ins);
        assert_eq!(node.state(), State::Base);
        assert_eq!(node.look_step(), 0);
    }

    #[test]
    fn phase_retry_gives_full_fraction() {
        let mut node = LeafNode::new();
        let ins_no_weapon = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = false;
        });
        node.tick(&ins_no_weapon);
        assert_eq!(node.state(), State::WeaponSearch);
        let ins_retry = inputs(|i| {
            i.in_combat = true;
            i.weapon_site_known = false;
            i.can_act = true;
            i.interrupt = Interrupt::OutOfMovePoints;
        });
        let result = node.tick(&ins_retry);
        assert_eq!(result.fraction, 1.0);
        assert!(result.turn_spent);
        assert_eq!(node.phase(), TurnPhase::Clear);
    }

    #[test]
    fn can_act_false_gives_full_fraction() {
        let mut node = LeafNode::new();
        let ins = inputs(|i| {
            i.in_combat = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.can_act = false;
        });
        let result = node.tick(&ins);
        assert_eq!(result.fraction, 1.0);
        assert!(result.turn_spent);
        assert_eq!(node.phase(), TurnPhase::Clear);
    }

    #[test]
    fn state_names() {
        assert_eq!(State::Base.printed_name(), Some("thinkBase"));
        assert_eq!(State::LookRound.printed_name(), Some("thinkLookRound"));
        assert_eq!(State::Attack.printed_name(), Some("thinkAttack"));
        assert_eq!(State::Return2Base.printed_name(), Some("thinkReturn2Base"));
        assert_eq!(
            State::WeaponSearch.printed_name(),
            Some("thinkWeaponSearch")
        );
        assert_eq!(State::WeaponTake.printed_name(), Some("thinkWeaponTake"));
        // KDR-131: the case HAS a printed name now -- the handler's own log strings
        // ("thinkMedkitTake"), not the dispatcher's.
        assert_eq!(State::KitTake.printed_name(), Some("thinkMedkitTake"));
        assert_ne!(State::Base.printed_name(), State::LookRound.printed_name());
    }

    // -----------------------------------------------------------------------
    // M11: AssaultEnemyNode
    // -----------------------------------------------------------------------

    /// Every state of the assault table, for the sweeps below.
    const ALL_ASSAULT: [AssaultState; 9] = [
        AssaultState::Fixed,
        AssaultState::LookRound,
        AssaultState::Attack,
        AssaultState::WeaponSearch,
        AssaultState::WeaponTake,
        AssaultState::Pursuit,
        AssaultState::Stopped,
        AssaultState::WaitMove,
        AssaultState::Interrupted,
    ];

    /// The inputs both classes are handed in the "there is nobody left to shoot at" situation --
    /// the one where the two behaviours part company.
    fn nothing_left_to_shoot() -> Inputs {
        inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.interrupt = Interrupt::None;
        })
    }

    /// **THE test.** On the very inputs that walk a `fixed` body home, an `assault` body goes
    /// hunting -- and it hunts the cell where it last saw the target.
    ///
    /// Both classes are driven side by side from the same state and the same inputs, so a
    /// regression that quietly puts assault bodies back on the fixed machine fails here rather than
    /// somewhere downstream.
    #[test]
    fn an_assault_body_hunts_where_a_fixed_body_walks_home() {
        // The assault node has to have SEEN the target for there to be a cell to chase; that is
        // `+84/+88`, written on the tick before.
        let mut assault = AssaultNode::new();
        assault.set_state(AssaultState::Attack);
        assault.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.target_hex = Some(4242);
            i.aimed_at_target = true;
        }));

        let gone = nothing_left_to_shoot();
        assault.tick(&gone);

        assert_eq!(
            assault.state(),
            AssaultState::Pursuit,
            "an assault body chases the last known position"
        );
        assert_eq!(
            assault.remembered_enemy(),
            Some(4242),
            "and it chases the exact cell thinkAttack copied out of +84/+88"
        );

        // The fixed body, same state, same inputs.
        let mut fixed = LeafNode::new();
        fixed.set_state(State::Attack);
        fixed.tick(&gone);
        assert_eq!(
            fixed.state(),
            State::Return2Base,
            "the fixed body still goes home -- otherwise this test proves nothing"
        );

        // The rejected reading, named: assault must NOT behave like fixed here. `AssaultState` has
        // no Return2Base variant at all, so the assertion is on the pair of behaviours.
        assert_ne!(
            assault.state(),
            AssaultState::Fixed,
            "\"stand still where you are\" is the fixed body's answer, not this one's"
        );
        assert_ne!(
            format!("{:?}", assault.state()),
            format!("{:?}", fixed.state()),
            "the two classes must not agree on this input"
        );
    }

    /// The nine states are the table's, in the table's order, at the table's addresses. A
    /// reordering -- which is exactly what the old project note had -- fails here.
    #[test]
    fn the_dispatch_table_is_the_engines() {
        let expected: [(AssaultState, usize, u32); 9] = [
            (AssaultState::Fixed, 0, 0x005A_6650),
            (AssaultState::LookRound, 1, 0x005A_6AC0),
            (AssaultState::Attack, 2, 0x005A_5B10),
            (AssaultState::WeaponSearch, 3, 0x005A_7480),
            (AssaultState::WeaponTake, 4, 0x005A_7860),
            (AssaultState::Pursuit, 5, 0x005A_6F70),
            (AssaultState::Stopped, 6, 0x0056_1140),
            (AssaultState::WaitMove, 7, 0x005A_6F40),
            (AssaultState::Interrupted, 8, 0x005A_7430),
        ];
        for (state, index, va) in expected {
            assert_eq!(state.index(), index, "{state:?} sits in the wrong slot");
            assert_eq!(state.handler_va(), va, "{state:?} names the wrong handler");
        }
        assert_eq!(ALL_ASSAULT.len(), 9, "the table has nine entries, not six");

        // The old note's claim, refuted by name: these three are helpers, not slots.
        for va in [0x005A_5000_u32, 0x005A_5230, 0x005A_4980] {
            assert!(
                !ALL_ASSAULT.iter().any(|state| state.handler_va() == va),
                "{va:#x} is a helper (`callers` proves it), not a table slot"
            );
        }
    }

    /// The two classes number their states differently, and confusing the two would send a weapon
    /// hunt on a walk home. Slot `3` is the one that bites.
    #[test]
    fn the_two_classes_do_not_share_state_numbers() {
        assert_eq!(AssaultState::WeaponSearch.index(), 3);
        assert_eq!(
            AssaultState::WeaponSearch.printed_name(),
            Some("thinkWeaponSearch")
        );
        // Fixed's own slot 3 is `thinkReturn2Base`, which assault does not have at all.
        assert_eq!(State::Return2Base.printed_name(), Some("thinkReturn2Base"));
        assert_ne!(
            AssaultState::WeaponSearch.printed_name(),
            State::Return2Base.printed_name()
        );
        assert!(
            !ALL_ASSAULT
                .iter()
                .any(|state| state.printed_name() == Some("thinkReturn2Base")),
            "no state of this class walks back to a post"
        );
    }

    /// **No return to post, proved by exhaustion rather than by assertion.** Every one of the nine
    /// states is driven through every combination of the seven booleans that can move it, and the
    /// state it lands in is always one of the nine -- there is nowhere else to go.
    ///
    /// The half that makes this worth writing is the control: on the same sweep the FIXED class
    /// does reach `Return2Base`, so "assault never goes home" is a difference and not a tautology
    /// about a smaller enum.
    #[test]
    fn nothing_in_the_assault_class_ever_walks_back_to_a_post() {
        let mut fixed_ever_went_home = false;
        for bits in 0_u32..128 {
            let make = || {
                inputs(|i| {
                    i.in_combat = true;
                    i.can_act = true;
                    i.has_usable_weapon = bits & 1 != 0;
                    i.target_found = bits & 2 != 0;
                    i.aimed_at_target = bits & 4 != 0;
                    i.shot_at = bits & 8 != 0;
                    i.enemy_reported = bits & 16 != 0;
                    i.route_available = bits & 32 != 0;
                    i.at_remembered_position = bits & 64 != 0;
                    i.sub_machine_finished = true;
                    i.target_hex = Some(7);
                })
            };
            for start in ALL_ASSAULT {
                let mut node = AssaultNode::new();
                node.set_state(start);
                node.set_remembered_enemy(Some(7));
                node.tick(&make());
                assert!(
                    ALL_ASSAULT.contains(&node.state()),
                    "{start:?} on bits {bits} left the table"
                );
            }
            for start in [State::Attack, State::WeaponTake, State::Return2Base] {
                let mut node = LeafNode::new();
                node.set_state(start);
                node.tick(&make());
                if node.state() == State::Return2Base {
                    fixed_ever_went_home = true;
                }
            }
        }
        assert!(
            fixed_ever_went_home,
            "the fixed class must reach Return2Base somewhere in this sweep, or the assault half \
             above proves nothing"
        );
    }

    /// Trigger one: "в меня стреляли". Alone, it takes a standing assault body into the chase --
    /// and the same input leaves a fixed body counting its idle turns.
    #[test]
    fn being_shot_at_starts_a_chase_that_a_fixed_body_never_starts() {
        let shot_at = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.shot_at = true;
        });

        let mut assault = AssaultNode::new();
        assault.tick(&shot_at);
        assert_eq!(assault.state(), AssaultState::Pursuit);
        assert_eq!(assault.last_trigger(), Some(PursuitTrigger::ShotAt));
        assert_eq!(assault.phase(), TurnPhase::Working, "the turn goes ON");
        // `sub_5A5230` writes `*(this+44) = 0` on the way out, so the idle count starts over.
        assert_eq!(assault.retries(), 0);

        let mut fixed = LeafNode::new();
        fixed.tick(&shot_at);
        assert_eq!(
            fixed.state(),
            State::Base,
            "a fixed body has no reaction to being shot at -- otherwise this proves nothing"
        );
        assert_eq!(fixed.retries(), 1, "it just counts another idle turn");
    }

    /// Trigger two: "мне сообщили о враге". Same destination, different flag, and it must be
    /// distinguishable from trigger one -- the two read different fields and chase different cells.
    #[test]
    fn a_report_from_an_ally_starts_a_chase_of_its_own() {
        let told = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.enemy_reported = true;
        });

        let mut assault = AssaultNode::new();
        assault.tick(&told);
        assert_eq!(assault.state(), AssaultState::Pursuit);
        assert_eq!(assault.last_trigger(), Some(PursuitTrigger::Reported));
        assert_ne!(
            assault.last_trigger(),
            Some(PursuitTrigger::ShotAt),
            "the two triggers are different fields and must stay tellable apart"
        );

        let mut fixed = LeafNode::new();
        fixed.tick(&told);
        assert_eq!(fixed.state(), State::Base);
    }

    /// The engine's order: `sub_5A5230` is called first, and its `return 1` leaves the handler
    /// before `sub_5A5000` is ever reached. With both flags up, the SHOT wins.
    #[test]
    fn the_shot_trigger_is_tested_before_the_report() {
        let both = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
            i.shot_at = true;
            i.enemy_reported = true;
        });
        let mut node = AssaultNode::new();
        node.tick(&both);
        assert_eq!(node.last_trigger(), Some(PursuitTrigger::ShotAt));
        assert_ne!(node.last_trigger(), Some(PursuitTrigger::Reported));
    }

    /// Both triggers are consulted from the SWEEP too, and they abandon it -- a fixed body on the
    /// same inputs turns another leg instead.
    #[test]
    fn a_trigger_abandons_the_sweep_where_a_fixed_body_carries_on_turning() {
        for (flag, expected) in [
            (PursuitTrigger::ShotAt, PursuitTrigger::ShotAt),
            (PursuitTrigger::Reported, PursuitTrigger::Reported),
        ] {
            let ins = inputs(|i| {
                i.in_combat = true;
                i.can_act = true;
                i.has_usable_weapon = true;
                i.target_found = false;
                i.shot_at = flag == PursuitTrigger::ShotAt;
                i.enemy_reported = flag == PursuitTrigger::Reported;
            });

            let mut assault = AssaultNode::new();
            assault.set_state(AssaultState::LookRound);
            assault.tick(&ins);
            assert_eq!(assault.state(), AssaultState::Pursuit, "{flag:?}");
            assert_eq!(assault.last_trigger(), Some(expected));
            assert_eq!(
                assault.look_step(),
                0,
                "the sweep was dropped, not advanced"
            );

            let mut fixed = LeafNode::new();
            fixed.set_state(State::LookRound);
            fixed.tick(&ins);
            assert_eq!(fixed.state(), State::LookRound);
            assert_eq!(fixed.look_step(), 1, "the fixed body turned another leg");
        }
    }

    /// The idle counter, both sides of the boundary and against the other class.
    ///
    /// `[0x697c40]` is `2` and `[0x697c28]` is `3`: an assault body stands still for exactly ONE
    /// turn and sweeps on the SECOND, a fixed body for two and sweeps on the third. A mutant that
    /// copies either constant into the other class fails on the very first assertion it reaches.
    #[test]
    fn an_assault_body_sweeps_one_turn_earlier_than_a_fixed_one() {
        assert_eq!(ASSAULT_RETRY_LIMIT, 2);
        assert_eq!(RETRY_LIMIT, 3);
        assert_ne!(ASSAULT_RETRY_LIMIT, RETRY_LIMIT);

        let ins = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
        });

        let mut assault = AssaultNode::new();
        let first = assault.tick(&ins);
        assert_eq!(assault.state(), AssaultState::Fixed, "turn 1 is still idle");
        assert_eq!(assault.retries(), 1);
        assert!(
            first.turn_spent,
            "\"еще не время обернуться\" ends the turn"
        );

        let second = assault.tick(&ins);
        assert_eq!(assault.state(), AssaultState::LookRound, "turn 2 sweeps");
        assert_eq!(assault.retries(), 0, "the counter is cleared on the way in");
        assert!(!second.turn_spent, "the sweep turn goes on (phase = 2)");

        // The control: two idle turns for the fixed body, and it is still standing there on the
        // turn the assault body has already started sweeping.
        let mut fixed = LeafNode::new();
        fixed.tick(&ins);
        fixed.tick(&ins);
        assert_eq!(
            fixed.state(),
            State::Base,
            "a fixed body is still idling on turn 2"
        );
        assert_ne!(fixed.state(), State::LookRound);
        fixed.tick(&ins);
        assert_eq!(fixed.state(), State::LookRound, "and sweeps on turn 3");
    }

    /// "Подойдем поближе": with a target it cannot shoot at, an assault body KEEPS ITS TURN and
    /// closes in. The fixed body handed the same interrupt spends the turn where it stands, which
    /// is what its own branch does -- it has no routing call at all.
    #[test]
    fn no_line_of_fire_closes_the_distance_instead_of_ending_the_turn() {
        let ins = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.target_hex = Some(11);
            i.aimed_at_target = false;
            i.route_available = true;
            i.interrupt = Interrupt::NoLineOfFire;
        });

        let mut assault = AssaultNode::new();
        assault.set_state(AssaultState::Attack);
        let ticked = assault.tick(&ins);
        assert_eq!(assault.state(), AssaultState::Attack);
        // `*(this+12) = 2` -- working, which is precisely NOT played out.
        assert_eq!(assault.phase(), TurnPhase::Working);
        assert_ne!(assault.phase(), TurnPhase::Spent);
        assert!(
            !ticked.turn_spent,
            "the turn is kept so the walk can happen"
        );
        assert_eq!(ticked.fraction, 0.0);

        let mut fixed = LeafNode::new();
        fixed.set_state(State::Attack);
        let fixed_ticked = fixed.tick(&ins);
        assert!(
            fixed_ticked.turn_spent,
            "the fixed body's own code-1 branch ends the turn -- otherwise this proves nothing"
        );
        assert_eq!(fixed_ticked.fraction, 1.0);
    }

    /// ...and with no route to walk, the same branch gives the turn up rather than inventing one.
    #[test]
    fn no_line_of_fire_and_no_route_ends_the_turn() {
        let mut node = AssaultNode::new();
        node.set_state(AssaultState::Attack);
        let ticked = node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.route_available = false;
            i.interrupt = Interrupt::NoLineOfFire;
        }));
        assert!(ticked.turn_spent);
        assert_eq!(ticked.fraction, 1.0);
        assert_eq!(node.state(), AssaultState::Attack);
    }

    /// `thinkPursuit`, every branch, with the exact state and phase each one writes.
    #[test]
    fn think_pursuit_takes_each_of_its_four_exits() {
        let base = |f: fn(&mut Inputs)| {
            inputs(|i| {
                i.in_combat = true;
                i.can_act = true;
                i.has_usable_weapon = true;
                f(i);
            })
        };

        // 1. "я увидел врага!" -- straight into the attack, remembering where it stood.
        let mut seen = AssaultNode::new();
        seen.set_state(AssaultState::Pursuit);
        seen.set_remembered_enemy(Some(5));
        seen.tick(&base(|i| {
            i.target_found = true;
            i.target_hex = Some(9);
        }));
        assert_eq!(seen.state(), AssaultState::Attack);

        // 2. "не хватило мувпоинтов" -- the turn ends, the chase does not.
        let mut spent = AssaultNode::new();
        spent.set_state(AssaultState::Pursuit);
        spent.set_remembered_enemy(Some(5));
        let ticked = spent.tick(&base(|i| {
            i.interrupt = Interrupt::OutOfMovePoints;
        }));
        assert!(ticked.turn_spent);
        assert_eq!(
            spent.state(),
            AssaultState::Pursuit,
            "still chasing next turn"
        );
        assert_eq!(spent.remembered_enemy(), Some(5));

        // 3. "никого не догнал - переход стационарное состояние" -- state 0, ON THE SPOT.
        let mut caught_nobody = AssaultNode::new();
        caught_nobody.set_state(AssaultState::Pursuit);
        caught_nobody.set_remembered_enemy(Some(5));
        caught_nobody.tick(&base(|i| i.at_remembered_position = true));
        assert_eq!(caught_nobody.state(), AssaultState::Fixed);
        assert_ne!(
            caught_nobody.state(),
            AssaultState::Pursuit,
            "giving up must actually leave the chase"
        );

        // 4. "идем в заданную точку" -- still walking, still chasing.
        let mut walking = AssaultNode::new();
        walking.set_state(AssaultState::Pursuit);
        walking.set_remembered_enemy(Some(5));
        let ticked = walking.tick(&base(|i| i.route_available = true));
        assert_eq!(walking.state(), AssaultState::Pursuit);
        assert!(!ticked.turn_spent);
        assert_eq!(walking.remembered_enemy(), Some(5));
    }

    /// The engine's re-dispatch: an unreachable chase cell is dropped and the handler returns TRUE,
    /// so the SAME frame reads "arrived" and gives up. Two dispatches, one frame.
    #[test]
    fn an_unreachable_chase_gives_up_in_the_same_frame() {
        let mut node = AssaultNode::new();
        node.set_state(AssaultState::Pursuit);
        node.set_remembered_enemy(Some(5));
        let ticked = node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.route_available = false;
        }));
        assert_eq!(ticked.steps, 2, "the handler re-dispatched exactly once");
        assert_eq!(node.state(), AssaultState::Fixed);
        assert_eq!(node.remembered_enemy(), None);
    }

    /// State `8` writes `state = 0` BEFORE it looks at the interrupt code -- the correction the
    /// instruction stream forced on the recon note, which showed only the phase write.
    #[test]
    fn the_interrupt_state_resets_first_and_reads_the_code_after() {
        // Code 0: state reset, and the handler re-dispatches (`mov al, 1`).
        let mut clean = AssaultNode::new();
        clean.set_state(AssaultState::Interrupted);
        let ticked = clean.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.interrupt = Interrupt::None;
        }));
        assert_eq!(clean.state(), AssaultState::Fixed);
        assert_ne!(clean.state(), AssaultState::Interrupted);
        assert!(ticked.steps >= 2, "code 0 re-dispatches");

        // Code 7: state reset ALL THE SAME, then phase = 3 and the frame stops.
        let mut out_of_points = AssaultNode::new();
        out_of_points.set_state(AssaultState::Interrupted);
        let ticked = out_of_points.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.interrupt = Interrupt::OutOfMovePoints;
        }));
        assert_eq!(
            out_of_points.state(),
            AssaultState::Fixed,
            "the reset is unconditional -- this is the line Hex-Rays dropped"
        );
        assert_eq!(ticked.steps, 1, "code 7 stops the frame");
        assert!(ticked.turn_spent);
    }

    /// KDR-131 волна C: код 0 разгружает очередь игнора ПО ОДНОМУ за раз
    /// (`0x5a743c`..`0x5a745d`: pop головы `+120`, затем `mov al, 1` — re-dispatch).
    /// `std::set` движка отдаёт наименьший ключ; список порта хранит порядок добавления,
    /// поэтому голова — раньше всех добавленный.
    #[test]
    fn the_interrupt_cleanup_pops_one_ignored_target_per_code_zero() {
        let mut node = AssaultNode::new();
        node.set_state(AssaultState::Interrupted);
        node.push_ignored(11);
        node.push_ignored(22);
        node.push_ignored(33);
        let ticked = node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.interrupt = Interrupt::None;
        }));
        assert_eq!(
            node.state(),
            AssaultState::Fixed,
            "the reset is unconditional"
        );
        assert!(
            ticked.steps >= 2,
            "the pop falls into the re-dispatch (`mov al, 1`)"
        );
        assert_eq!(node.ignored_targets(), &[22, 33], "exactly the FRONT left");

        // Код 7 pop НЕ делает: очередь нетронута, ход доигран.
        let mut keeps = AssaultNode::new();
        keeps.set_state(AssaultState::Interrupted);
        keeps.push_ignored(11);
        keeps.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.interrupt = Interrupt::OutOfMovePoints;
        }));
        assert_eq!(keeps.ignored_targets(), &[11], "code 7 never pops");

        // Код 1 — тоже только re-dispatch, без разгрузки.
        let mut keeps_too = AssaultNode::new();
        keeps_too.set_state(AssaultState::Interrupted);
        keeps_too.push_ignored(11);
        keeps_too.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.interrupt = Interrupt::NoLineOfFire;
        }));
        assert_eq!(keeps_too.ignored_targets(), &[11]);
    }

    /// State `7` lands in `thinkFixed`, which is state `0`. Fixed's equivalent branch lands in ITS
    /// state `3`, and that is `thinkReturn2Base` -- the difference is the whole point.
    #[test]
    fn the_wait_state_returns_to_thinkfixed_and_not_to_a_post() {
        let mut node = AssaultNode::new();
        node.set_state(AssaultState::WaitMove);
        node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.sub_machine_finished = true;
        }));
        assert_eq!(node.state(), AssaultState::Fixed);

        let mut still_waiting = AssaultNode::new();
        still_waiting.set_state(AssaultState::WaitMove);
        still_waiting.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.sub_machine_finished = false;
        }));
        assert_eq!(still_waiting.state(), AssaultState::WaitMove);

        // The fixed class on the same branch goes home instead.
        let mut fixed = LeafNode::new();
        fixed.set_state(State::KitTake);
        fixed.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.sub_machine_finished = true;
        }));
        assert_eq!(fixed.state(), State::Return2Base);
    }

    /// State `6` is `xor al, al; ret 4`. It does nothing, it never leaves, and it must not grow a
    /// transition -- there is nothing in the original to grow one from.
    #[test]
    fn the_stopped_state_does_nothing_whatever_it_is_asked() {
        for bits in 0_u32..64 {
            let mut node = AssaultNode::new();
            node.set_state(AssaultState::Stopped);
            let ticked = node.tick(&inputs(|i| {
                i.in_combat = true;
                i.can_act = true;
                i.has_usable_weapon = bits & 1 != 0;
                i.target_found = bits & 2 != 0;
                i.shot_at = bits & 4 != 0;
                i.enemy_reported = bits & 8 != 0;
                i.route_available = bits & 16 != 0;
                i.aimed_at_target = bits & 32 != 0;
            }));
            assert_eq!(node.state(), AssaultState::Stopped, "bits {bits}");
            assert_eq!(ticked.steps, 1, "bits {bits}");
        }
    }

    /// `thinkWeaponSearch` (`sub_5A7480`) never writes `state` itself: the only way out of it is the
    /// shared pickup helper `sub_5A4980`, and every other branch decides the PHASE and stays.
    ///
    /// Replaces the old "these two bodies were not read, so they must not move" test -- the second
    /// recon pass read both, and this is what it read.
    #[test]
    fn weapon_search_only_ever_leaves_through_the_pickup_helper() {
        // Standing on the remembered cell with nothing to pick up: the turn is given up, in state 3.
        let mut stuck = AssaultNode::new();
        stuck.set_state(AssaultState::WeaponSearch);
        stuck.set_remembered_enemy(Some(7));
        let ticked = stuck.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.at_remembered_position = true;
            i.weapon_taken = false;
        }));
        assert_eq!(stuck.state(), AssaultState::WeaponSearch);
        assert!(ticked.turn_spent, "phase = 3 ends the turn on the spot");

        // ...and with the helper answering, THAT is the move to state 4.
        let mut took = AssaultNode::new();
        took.set_state(AssaultState::WeaponSearch);
        took.set_remembered_enemy(Some(7));
        took.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.at_remembered_position = true;
            i.weapon_taken = true;
        }));
        assert_eq!(took.state(), AssaultState::WeaponTake);

        // No cell to walk to at all -> the same "give the turn up", still in state 3. This is what
        // an unarmed assault body does in this port every turn, because nothing offers it a cell.
        let mut nowhere = AssaultNode::new();
        nowhere.set_state(AssaultState::WeaponSearch);
        let ticked = nowhere.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
        }));
        assert_eq!(nowhere.state(), AssaultState::WeaponSearch);
        assert!(ticked.turn_spent);

        // A cell and a route -> the walk is queued and the turn goes ON (phase = 2).
        let mut walking = AssaultNode::new();
        walking.set_state(AssaultState::WeaponSearch);
        walking.set_remembered_enemy(Some(7));
        let ticked = walking.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.route_available = true;
        }));
        assert_eq!(walking.state(), AssaultState::WeaponSearch);
        assert!(!ticked.turn_spent, "phase = 2 keeps the turn open");

        // An empty route re-dispatches the SAME handler (the engine's `ret = 1`), which is why the
        // frame takes more than one step -- and it must terminate on the pass after, because that
        // one reads "no cell" and gives the turn up.
        let mut blocked = AssaultNode::new();
        blocked.set_state(AssaultState::WeaponSearch);
        blocked.set_remembered_enemy(Some(7));
        let ticked = blocked.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.route_available = false;
        }));
        assert_eq!(blocked.state(), AssaultState::WeaponSearch);
        assert_eq!(
            ticked.steps, 2,
            "an empty route re-dispatches once, it is not a state change and it is not a loop"
        );
        assert!(ticked.turn_spent, "and the pass after it ends the turn");
    }

    /// `thinkWeaponTake` (`sub_5A7860`) always returns `0` and has exactly ONE exit -- `state = 0`.
    /// There is no walk home for it to take, which is the whole point of the class.
    #[test]
    fn weapon_take_always_ends_in_thinkfixed_and_never_at_a_post() {
        // Took it.
        let mut took = AssaultNode::new();
        took.set_state(AssaultState::WeaponTake);
        let ticked = took.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.weapon_taken = true;
        }));
        assert_eq!(took.state(), AssaultState::Fixed);
        assert_eq!(ticked.steps, 1, "the handler never re-dispatches");

        // Did not arrive, and nothing to take -> back to thinkFixed anyway, with the turn open.
        let mut missed = AssaultNode::new();
        missed.set_state(AssaultState::WeaponTake);
        missed.set_remembered_enemy(Some(7));
        missed.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.at_remembered_position = false;
        }));
        assert_eq!(missed.state(), AssaultState::Fixed);

        // Out of move points -> the turn ends where the body stands, and the state does NOT move.
        let mut spent = AssaultNode::new();
        spent.set_state(AssaultState::WeaponTake);
        let ticked = spent.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.interrupt = Interrupt::OutOfMovePoints;
        }));
        assert_eq!(spent.state(), AssaultState::WeaponTake);
        assert!(ticked.turn_spent);
    }

    /// Vtable slots 7 and 8 are the SAME two functions for both classes (`0x5A4B90` / `0x59CE60`),
    /// so both leaves have them and both answer the same way.
    ///
    /// `docs/audit/recon-assault-node.md` §1 called state `6` dead code; the second pass found the
    /// two slots in `vtables.tsv` and refuted it. This test is that refutation.
    #[test]
    fn slot_eight_switches_either_class_off_and_slot_seven_says_so() {
        let mut assault = AssaultNode::new();
        assert!(!assault.is_stopped(false), "a fresh node is not stopped");
        assault.stop();
        assert_eq!(assault.state(), AssaultState::Stopped, "state = 6");
        assert!(assault.is_stopped(false));
        // `*(this+4) == 0` is the second term: a node with an activity still playing is NOT stopped.
        assert!(!assault.is_stopped(true));

        let mut fixed = LeafNode::new();
        assert!(!fixed.is_stopped(false));
        fixed.stop();
        assert_eq!(fixed.state(), State::Stopped);
        assert!(fixed.is_stopped(false));
        assert!(!fixed.is_stopped(true));

        // ...and a stopped FIXED leaf thinks no further, whatever it is asked -- `sub_59CCE0` has no
        // `case 6`, so the value falls into its default arm and leaves the loop.
        for bits in 0_u32..32 {
            let mut node = LeafNode::new();
            node.stop();
            let ticked = node.tick(&inputs(|i| {
                i.in_combat = true;
                i.can_act = true;
                i.has_usable_weapon = bits & 1 != 0;
                i.target_found = bits & 2 != 0;
                i.aimed_at_target = bits & 4 != 0;
                i.route_available = bits & 8 != 0;
                i.at_home = bits & 16 != 0;
            }));
            assert_eq!(node.state(), State::Stopped, "bits {bits}");
            assert_eq!(ticked.steps, 1, "bits {bits}");
        }
    }

    /// The engine's own fall-through, pinned so nobody "fixes" it: a body that spots somebody while
    /// standing where it wants to stand sets state `2` and then KEEPS THINKING, so a shot arriving
    /// in the same frame sends it chasing the shooter instead.
    ///
    /// `0x5a680a jne` is the only exit from that branch, and this port never takes it (no hex
    /// comparator, so `repositioning` is never true).
    #[test]
    fn spotting_an_enemy_does_not_stop_thinkfixed_thinking() {
        let seen_and_shot = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.target_hex = Some(3);
            i.shot_at = true;
        });
        let mut node = AssaultNode::new();
        node.tick(&seen_and_shot);
        assert_eq!(
            node.state(),
            AssaultState::Pursuit,
            "the trigger runs AFTER the target was taken -- 0x5a6828 follows 0x5a6803"
        );
        assert_ne!(node.state(), AssaultState::Attack);

        // ...and with the repositioning walk queued, the handler leaves at `0x5a680a` instead.
        let mut repositioning = AssaultNode::new();
        let mut ins = seen_and_shot;
        ins.repositioning = true;
        repositioning.tick(&ins);
        assert_eq!(repositioning.state(), AssaultState::Attack);
        assert_ne!(repositioning.state(), AssaultState::Pursuit);
    }

    /// A grenade alone arms an assault body: the engine's test is "no assault weapon AND no
    /// grenade", not "no weapon".
    #[test]
    fn the_two_gates_of_the_assault_class_match_the_fixed_ones_where_they_should() {
        // Unarmed person -> weapon hunt (slot 3 of THIS class).
        let mut person = AssaultNode::new();
        person.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = false;
        }));
        assert_eq!(person.state(), AssaultState::WeaponSearch);

        // Unarmed VEHICLE -> no weapon-search state exists for a tech class.
        let mut vehicle = AssaultNode::new();
        vehicle.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = false;
            i.tech = true;
        }));
        assert_ne!(vehicle.state(), AssaultState::WeaponSearch);
        assert_eq!(vehicle.state(), AssaultState::Fixed);
    }

    /// Both gates of the dispatcher, and the fraction, behave exactly as the fixed class's do --
    /// `sub_5A4560` and `sub_59CCE0` share that shell verbatim.
    #[test]
    fn the_assault_dispatcher_keeps_the_shared_gates() {
        let mut busy = AssaultNode::new();
        let ticked = busy.tick(&inputs(|i| {
            i.previous_action_busy = true;
            i.in_combat = true;
            i.target_found = true;
        }));
        assert_eq!(
            ticked,
            Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0
            }
        );
        assert_eq!(busy.state(), AssaultState::Fixed);

        let mut peace = AssaultNode::new();
        let ticked = peace.tick(&inputs(|_| {}));
        assert_eq!(
            ticked,
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0
            }
        );
    }

    /// The sweep is three legs and ends in `thinkFixed`, counted exactly.
    #[test]
    fn the_assault_sweep_runs_three_legs_and_ends_in_thinkfixed() {
        let ins = inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
        });
        let mut node = AssaultNode::new();
        node.set_state(AssaultState::LookRound);

        node.tick(&ins);
        assert_eq!(node.look_step(), 1);
        assert_eq!(node.state(), AssaultState::LookRound);
        node.tick(&ins);
        assert_eq!(node.look_step(), 2);
        assert_eq!(node.state(), AssaultState::LookRound);
        let ticked = node.tick(&ins);
        assert_eq!(node.state(), AssaultState::Fixed);
        assert_eq!(node.look_step(), 0);
        assert!(
            ticked.turn_spent,
            "\"полностью закончил разворот\": phase = 3"
        );
    }

    // -- KDR-147/D6: `sub_530FD0`, половина маршрута ---------------------------------------

    /// Приёмка аудита §2.2: пути длиной 1..5 — оставшиеся клетки и направление. Путь задан в
    /// портовом движковом порядке (первый шаг — сосед тела, последний — цель); остаётся
    /// ближняя к телу половина `ceil(n/2)`, направление — к цели.
    #[test]
    fn half_route_keeps_the_near_ceil_half_for_paths_of_one_to_five() {
        let route: Vec<usize> = vec![11, 12, 13, 14, 15];
        assert_eq!(
            half_route(&route[..1]),
            &[11],
            "n=1: erase(0) — не режется вовсе"
        );
        assert_eq!(
            half_route(&route[..2]),
            &[11],
            "n=2: стирается дальняя, остаётся ближняя"
        );
        assert_eq!(
            half_route(&route[..3]),
            &[11, 12],
            "n=3: остаётся ceil(3/2)=2 ближних"
        );
        assert_eq!(
            half_route(&route[..4]),
            &[11, 12],
            "n=4: остаётся 2 ближних"
        );
        assert_eq!(
            half_route(&route[..5]),
            &[11, 12, 13],
            "n=5: остаётся 3 ближних"
        );
    }

    /// НЕ `resize(floor(n/2))` — опровергнутое аудитом чтение оставило бы ПОЛОВИНУ С ДРУГОЙ
    /// стороны (дальнюю) на нечётных длинах: n=3 дало бы [11] вместо [11,12].
    #[test]
    fn half_route_is_not_a_floor_resize() {
        let route: Vec<usize> = vec![11, 12, 13];
        assert_ne!(half_route(&route), vec![11]);
        assert_eq!(half_route(&route), vec![11, 12]);
    }

    // -- M12: the `*HexComparator` pipeline ------------------------------------------------

    /// The scan is HALF-OPEN: it reaches `cx + r - 1` and never `cx + r`, while it does reach
    /// `cx - r`. Pinned on both sides of both ends, because a symmetric `..=` disc is the obvious
    /// thing to write and produces a set that differs only at the rim.
    #[test]
    fn the_candidate_disc_is_lopsided_by_one_cell_on_the_high_side() {
        let cells = candidate_disc((20, 20), 10, 57, 77);
        assert!(cells.contains(&(10, 20)), "cx - r must be in");
        assert!(cells.contains(&(29, 20)), "cx + r - 1 must be in");
        assert!(!cells.contains(&(30, 20)), "cx + r must be OUT");
        assert!(cells.contains(&(20, 10)), "cy - r must be in");
        assert!(cells.contains(&(20, 29)), "cy + r - 1 must be in");
        assert!(!cells.contains(&(20, 30)), "cy + r must be OUT");
    }

    /// A DISC, not the square the loops scan -- and a disc drawn with a TRUNCATED root, which is a
    /// whole cell fatter than the obvious `sqrt(..) <= r`.
    ///
    /// The last two assertions are the P1-17 correction (`0x5B481F cvttss2si`): a cell whose true
    /// distance is `10.8` truncates to `10` and IS admitted, where the port used to drop it. Pinned
    /// in both directions so a "tidy-up" back to a float compare fails here rather than in a live
    /// run.
    #[test]
    fn the_candidate_disc_rejects_the_corners_of_its_own_scan_square() {
        let cells = candidate_disc((20, 20), 10, 57, 77);
        // sqrt(2)*10 = 14.14, truncated 14 > 10.
        assert!(!cells.contains(&(29, 29)));
        // sqrt(6^2 + 8^2) = 10 exactly.
        assert!(cells.contains(&(26, 28)));
        // sqrt(6^2 + 9^2) = 10.81, truncated 10 -- IN, and only because of the truncation.
        assert!(cells.contains(&(26, 29)));
        // sqrt(6^2 + 10^2) = 11.66, truncated 11 -- out. The fat rim is one cell wide, not two.
        assert!(!cells.contains(&(26, 30)));
    }

    /// The disc is clipped by the map, and a centre near the rim simply yields fewer cells --
    /// there is no wrap and no clamp-to-edge.
    #[test]
    fn the_candidate_disc_is_clipped_by_the_map_bounds() {
        let cells = candidate_disc((1, 1), 10, 57, 77);
        assert!(cells.iter().all(|&(x, y)| x < 57 && y < 77));
        assert!(cells.contains(&(0, 0)));
        // Exactly the in-bounds half of the disc, counted by hand against the same rule.
        let expected = (-10_i32..10)
            .flat_map(|dx| (-10_i32..10).map(move |dy| (dx, dy)))
            .filter(|&(dx, dy)| {
                #[expect(clippy::cast_precision_loss, reason = "small integers")]
                let root = ((dx * dx + dy * dy) as f32).sqrt();
                #[expect(clippy::cast_possible_truncation, reason = "the engine's `cvttss2si`")]
                let far = root as i32;
                far <= 10 && 1 + dx >= 0 && 1 + dy >= 0
            })
            .count();
        assert_eq!(cells.len(), expected);
    }

    /// A radius of zero yields nothing at all: the half-open scan `cx..cx` is empty. The engine's
    /// own answer, and the reason this is asserted is that a `..=` port would return one cell.
    #[test]
    fn a_zero_radius_disc_is_empty_not_the_centre_cell() {
        assert!(candidate_disc((20, 20), 0, 57, 77).is_empty());
        assert!(candidate_disc((20, 20), -3, 57, 77).is_empty());
    }

    /// KDR-147/D6, приёмка аудита §2.3: точные таблицы r=1 и r=2. Обе совпадают со СВОИМ
    /// скан-квадратом — на таких радиусах усечённый `sqrt` ещё не выбрасывает углов
    /// (sqrt(2)=1.41 -> 1, sqrt(8)=2.83 -> 2), поэтому диск «толще» геометрического: это
    /// оригинальное свойство, а не баг порта. Порядок выдачи — скановый, x-major.
    #[test]
    fn the_candidate_disc_exact_tables_for_radii_one_and_two() {
        assert_eq!(
            candidate_disc((10, 10), 1, 57, 77),
            vec![(9, 9), (9, 10), (10, 9), (10, 10)],
            "r=1: полузакрытый скан x,y в [9,11), все четыре проходят усечённый sqrt"
        );
        assert_eq!(
            candidate_disc((10, 10), 2, 57, 77).len(),
            16,
            "r=2: весь скан-квадрат [8,12)^2 — углы sqrt(8)=2.83 усекаются до 2 и проходят"
        );
        let r2 = candidate_disc((10, 10), 2, 57, 77);
        assert_eq!(r2[0], (8, 8), "первый кандидат — левый верх скана");
        assert_eq!(r2[15], (11, 11), "последний — правый низ скана");
    }

    /// Край карты при r=1: скан уходит за границы, остаётся одна клетка.
    #[test]
    fn the_candidate_disc_at_the_map_corner_is_one_cell() {
        assert_eq!(candidate_disc((0, 0), 1, 57, 77), vec![(0, 0)]);
    }

    /// `sub_5B48A0` keeps `candidates[0]` as its opening best and only swaps on a `true`. So a
    /// predicate that always refuses leaves the FIRST cell winning, not the last.
    #[test]
    fn the_reducer_starts_from_the_first_candidate_and_swaps_only_on_true() {
        let cells = [1_u32, 2, 3, 4];
        assert_eq!(pick_best(&cells, |_, _| false), Some(1));
        assert_eq!(pick_best(&cells, |_, _| true), Some(4));
        assert_eq!(pick_best(&cells, |c, b| c > b), Some(4));
        assert_eq!(pick_best(&cells, |c, b| c < b), Some(1));
    }

    /// An empty list has NO winner. The engine writes `(0, 0)`, which is a real cell on every
    /// shipped map -- returning it would walk bodies to the map corner, so this reports `None` and
    /// the caller decides.
    #[test]
    fn the_reducer_reports_no_winner_for_an_empty_list() {
        let none: [u32; 0] = [];
        assert_eq!(pick_best(&none, |_, _| true), None);
        assert_ne!(
            pick_best(&none, |_: u32, _: u32| true),
            Some(0),
            "the engine's own (0,0) must NOT be forwarded as a cell"
        );
    }

    /// The distance is PLANAR -- the third component of both points is never read. Asserted with
    /// an exact value, because "close enough" would pass for a 3-D distance too.
    #[test]
    fn the_comparator_distance_ignores_height_entirely() {
        assert_eq!(plane_distance([0.0, 0.0], [3.0, 4.0]), 5.0);
        assert_eq!(plane_distance([1.0, 1.0], [1.0, 1.0]), 0.0);
    }

    /// `if (v4 > 1) --v4;` -- both sides of the boundary, and the two values it leaves alone.
    #[test]
    fn the_range_loses_exactly_one_above_one_and_nothing_at_or_below_it() {
        assert_eq!(HexComparator::effective_range(0), 0);
        assert_eq!(HexComparator::effective_range(1), 1);
        assert_eq!(HexComparator::effective_range(2), 1);
        assert_eq!(HexComparator::effective_range(20), 19);
    }

    /// An unloaded firearm rates ZERO, because the engine's `je` skips the whole sum. This is the
    /// engine's behaviour reproduced, not an omission -- so it is pinned with `assert_ne!` against
    /// the plausible alternative (falling back to the weapon's own range).
    #[test]
    fn an_unloaded_weapon_has_no_range_at_all() {
        assert_eq!(HexComparator::person_range(20, None), 0);
        assert_ne!(
            HexComparator::person_range(20, None),
            20,
            "the engine does NOT fall back to the weapon's own range"
        );
        assert_eq!(HexComparator::person_range(20, Some(6)), 26);
    }

    /// The primary gate: a cell from which the target is within range beats one from which it is
    /// not, whichever way round the two are handed over.
    #[test]
    fn a_cell_in_weapon_range_of_the_target_beats_one_outside_it() {
        // Owner at the origin, target ten units east, range 11 -> effective 10.
        let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 11);
        let inside = [5.0, 0.0]; // 5 from the target
        let outside = [-20.0, 0.0]; // 30 from the target
        assert!(comp.fixed_prefers(inside, outside));
        assert!(!comp.fixed_prefers(outside, inside));
    }

    /// The tie-break, and the whole reason the class exists: with BOTH cells able to shoot, the
    /// one nearer to where the body was standing wins. Reversed (`>` the other way) this test
    /// fails, which is the mutation that would turn a stationary guard into a patrol.
    #[test]
    fn with_both_cells_in_range_the_one_nearer_the_owners_own_point_wins() {
        let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
        let near_home = [1.0, 0.0];
        let far_from_home = [8.0, 0.0];
        assert!(comp.fixed_prefers(near_home, far_from_home));
        assert!(!comp.fixed_prefers(far_from_home, near_home));
    }

    /// With BOTH cells out of range the same tie-break runs -- the body does not creep toward the
    /// target when it cannot shoot from anywhere. `assert_ne!` against the "step toward the enemy"
    /// reading that the port used to implement.
    #[test]
    fn with_both_cells_out_of_range_it_still_prefers_the_one_nearer_home() {
        let comp = HexComparator::new([0.0, 0.0], [100.0, 0.0], 5);
        let near_home = [1.0, 0.0];
        let near_target = [50.0, 0.0];
        assert!(comp.fixed_prefers(near_home, near_target));
        assert!(
            !comp.fixed_prefers(near_target, near_home),
            "a fixed body must NOT close on a target it cannot reach"
        );
    }

    /// A candidate at EXACTLY the effective range counts as able to shoot (`range >= dist`), and
    /// one a hair beyond does not. Both sides of the boundary.
    #[test]
    fn the_range_gate_admits_the_boundary_and_refuses_the_cell_past_it() {
        // Owner and target on the same spot, range 11 -> effective 10.
        let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 11);
        let at_limit = [10.0, 0.0];
        let past_limit = [10.001, 0.0];
        // `at_limit` counts as able to shoot, so a cell a hair further out loses the primary gate
        // outright -- not on the tie-break, which would have preferred it for being nearer home.
        assert!(!comp.fixed_prefers(past_limit, at_limit), "10.001 > 10.0");
        assert!(comp.fixed_prefers(at_limit, past_limit), "10.0 <= 10.0");
        // ...and with BOTH past the limit the gate stops applying and the tie-break decides, which
        // is the branch that would silently absorb an off-by-one in the gate.
        let far = [40.0, 0.0];
        assert!(comp.fixed_prefers(past_limit, far));
    }

    /// The four kinds must reach four DIFFERENT bodies. If anyone ever wires one of them up by
    /// copying another, this fails: `owner` and `target` are placed so that the same pair of cells
    /// gets a different answer from each.
    #[test]
    fn each_kind_dispatches_to_its_own_predicate() {
        // Owner at the origin, target 12 away, a rifle that reaches from anywhere: both candidates
        // are in range, so the range gate abstains and the tails decide.
        let in_range = HexComparator::new([0.0, 0.0], [12.0, 0.0], 41);
        let (near_owner, far_from_owner) = ([1.0, 0.0], [8.0, 0.0]);

        // Fixed keeps its post; Patrol is its exact mirror.
        assert!(in_range.prefers(HexComparatorKind::Fixed, near_owner, far_from_owner));
        assert!(!in_range.prefers(HexComparatorKind::Patrol, near_owner, far_from_owner));
        assert!(in_range.prefers(HexComparatorKind::Patrol, far_from_owner, near_owner));

        // Assault does not look at the post at all: `far_from_owner` is 4.0 from the target, inside
        // the 5.0 ring, and `near_owner` is 11.0, outside it -- so it answers the opposite of Fixed.
        assert!(!in_range.prefers(HexComparatorKind::Assault, near_owner, far_from_owner));
        assert!(in_range.prefers(HexComparatorKind::Assault, far_from_owner, near_owner));

        // WalkingTech only parts company with Fixed when NOTHING is in range: then it closes in.
        let out_of_range = HexComparator::new([0.0, 0.0], [20.0, 0.0], 2);
        let (near_owner, near_target) = ([1.0, 0.0], [15.0, 0.0]);
        assert!(out_of_range.prefers(HexComparatorKind::Fixed, near_owner, near_target));
        assert!(!out_of_range.prefers(HexComparatorKind::WalkingTech, near_owner, near_target));
        assert!(out_of_range.prefers(HexComparatorKind::WalkingTech, near_target, near_owner));
    }

    /// `PatrolHexComparator` (`sub_5B3C10`) prefers the cell FARTHER from the body's own point --
    /// the mirror of `fixed`, and the single most likely thing to get inverted while transcribing.
    #[test]
    fn the_patrol_comparator_walks_away_from_its_own_point() {
        // Both candidates are inside weapon range of the target, so the first two gates abstain and
        // the "both in range" tail decides against the OWNER point.
        let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
        let (near_home, far_from_home) = ([1.0, 0.0], [8.0, 0.0]);
        assert!(comp.patrol_prefers(far_from_home, near_home));
        assert!(!comp.patrol_prefers(near_home, far_from_home));
        // ...and `fixed`, on the very same inputs, answers the opposite. This is the assertion that
        // fails if both were transcribed with the same operand order.
        assert!(comp.fixed_prefers(near_home, far_from_home));
        assert!(!comp.fixed_prefers(far_from_home, near_home));
    }

    /// `>=` and not `>`: an exact tie hands the win to the CANDIDATE, so with everything
    /// equidistant a patrol takes the LAST cell scanned where a fixed body keeps the FIRST.
    #[test]
    fn the_patrol_comparator_breaks_an_exact_tie_towards_the_candidate() {
        let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
        let (a, b) = ([0.0, 3.0], [3.0, 0.0]);
        assert!(comp.patrol_prefers(a, b), "equal distances, `>=` says yes");
        assert!(!comp.fixed_prefers(a, b), "...and `>` says no");
    }

    /// Out of range, a patrol measures against the TARGET and still prefers the farther cell --
    /// the second of its two branches, which uses a different reference point from the first.
    #[test]
    fn the_patrol_comparator_out_of_range_measures_to_the_target() {
        // Range 1 puts both candidates out of range of a target 20 away.
        let comp = HexComparator::new([0.0, 0.0], [20.0, 0.0], 2);
        let (near_target, far_from_target) = ([15.0, 0.0], [2.0, 0.0]);
        assert!(comp.patrol_prefers(far_from_target, near_target));
        assert!(!comp.patrol_prefers(near_target, far_from_target));
    }

    /// The gate is a PREFERENCE, not a filter -- a cell in range always beats a cell out of it, in
    /// every one of the four bodies, and that is why "no cell passed" cannot happen.
    #[test]
    fn every_comparator_puts_a_cell_in_range_above_one_out_of_range() {
        let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 6);
        // 5.0 from the target (in range), against 10.0 from it (out of range).
        let (inside, outside) = ([5.0, 0.0], [0.0, 0.0]);
        for kind in [
            HexComparatorKind::Fixed,
            HexComparatorKind::Patrol,
            HexComparatorKind::WalkingTech,
        ] {
            assert!(comp.prefers(kind, inside, outside), "{kind:?} takes it");
            assert!(!comp.prefers(kind, outside, inside), "{kind:?} keeps it");
        }
    }

    /// `WalkingTechHexComparator`'s third branch, the one `fixed` has not got: with NOTHING in
    /// range, walking armour closes on the target instead of hugging its own point.
    #[test]
    fn walking_tech_closes_in_when_nothing_is_in_range() {
        let comp = HexComparator::new([0.0, 0.0], [20.0, 0.0], 2);
        let (near_target, near_owner) = ([15.0, 0.0], [1.0, 0.0]);
        assert!(comp.walking_tech_prefers(near_target, near_owner));
        assert!(!comp.walking_tech_prefers(near_owner, near_target));
        // `fixed` on the same inputs does the opposite -- this is the whole difference.
        assert!(comp.fixed_prefers(near_owner, near_target));
    }

    /// ...and with something in range it behaves exactly like `fixed`: nearer to its own point.
    #[test]
    fn walking_tech_in_range_hugs_its_own_point_like_fixed() {
        let comp = HexComparator::new([0.0, 0.0], [10.0, 0.0], 21);
        let (near_home, far_from_home) = ([1.0, 0.0], [8.0, 0.0]);
        assert!(comp.walking_tech_prefers(near_home, far_from_home));
        assert!(!comp.walking_tech_prefers(far_from_home, near_home));
    }

    /// `AssaultHexComparator`'s tail is a STAND-OFF: the best cell is as close to `5.0` as it can
    /// get FROM BELOW. All three of its branches, on the ring the disassembly reads.
    #[test]
    fn the_assault_tail_prefers_the_cell_just_inside_five() {
        let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 0);
        let at = |d: f32| [d, 0.0];

        // Both outside: come closer.
        assert!(comp.assault_standoff(at(6.0), at(9.0)));
        assert!(!comp.assault_standoff(at(9.0), at(6.0)));
        // One of each: the one inside wins, however far inside it is.
        assert!(comp.assault_standoff(at(0.5), at(5.001)));
        assert!(!comp.assault_standoff(at(5.001), at(0.5)));
        // Both inside: back off towards the ring.
        assert!(comp.assault_standoff(at(4.9), at(1.0)));
        assert!(!comp.assault_standoff(at(1.0), at(4.9)));
        // The ring itself counts as inside -- `<= 5.0`, not `< 5.0`.
        assert!(comp.assault_standoff(at(5.0), at(5.001)));
    }

    /// The stand-off ignores the weapon range: it is the one predicate of the four whose tail never
    /// looks at `v4`. If the range ever leaks into it, this fails.
    #[test]
    fn the_assault_tail_ignores_the_weapon_range() {
        let close = HexComparator::new([0.0, 0.0], [0.0, 0.0], 1);
        let long = HexComparator::new([0.0, 0.0], [0.0, 0.0], 40);
        let (a, b) = ([4.9, 0.0], [1.0, 0.0]);
        assert_eq!(close.assault_standoff(a, b), long.assault_standoff(a, b));
    }

    /// The `5.0` is the engine's own dword at `0x68B200`, and it is the SIDE of the comparison that
    /// carries it -- a cell exactly on the ring beats one a hair outside.
    #[test]
    fn the_standoff_constant_is_five() {
        assert_eq!(ASSAULT_STANDOFF, 5.0);
    }

    /// `FixedEnemyNode` swaps its OWN comparator between the two branches of `thinkBase`: the
    /// guard who spots you himself charges to the stand-off ring, the one told over the radio does
    /// not leave his post.
    #[test]
    fn a_stationary_guard_who_sees_you_himself_uses_the_assault_comparator() {
        assert_eq!(
            LeafNode::comparator_kind(true),
            HexComparatorKind::Assault,
            "|F|thinkBase: я увидел врага! -> sub_5B30D0"
        );
        assert_eq!(
            LeafNode::comparator_kind(false),
            HexComparatorKind::Fixed,
            "|F|thinkBase: моя команда засекла врага! -> sub_5B30F0"
        );
    }

    /// ⭐ The check recon itself asked for: a patrol and a stationary body standing the SAME
    /// distance from the SAME target, choosing out of the SAME candidate list, must walk apart.
    ///
    /// This is the one failure a formula test cannot catch. If the predicate is not really plugged
    /// into the pipeline -- if both classes end up running the same `operator()` -- every unit test
    /// above still passes and both bodies pick the same cell.
    #[test]
    fn a_patrol_and_a_stationary_body_choose_opposite_cells() {
        // The body stands at the origin; the enemy is 12 away along +x. The candidates are the real
        // pipeline's: a disc around the post, laid out on a unit grid.
        let owner = [0.0_f32, 0.0];
        let target = [12.0_f32, 0.0];
        let cells: Vec<[f32; 2]> = candidate_disc((10, 10), 6, 40, 40)
            .into_iter()
            .map(|(x, y)| [(x as f32) - 10.0, (y as f32) - 10.0])
            .collect();
        assert!(cells.len() > 20, "the disc really has candidates in it");

        // A rifle that reaches the enemy from anywhere in the disc, so the range gate abstains on
        // every pair and the tie-break -- the part that differs -- is what decides.
        let comp = HexComparator::new(owner, target, 41);

        let patrol = pick_best(&cells, |c, b| comp.prefers(HexComparatorKind::Patrol, c, b))
            .expect("a winner always exists");
        let stationary = pick_best(&cells, |c, b| comp.prefers(HexComparatorKind::Fixed, c, b))
            .expect("a winner always exists");

        assert_ne!(
            patrol, stationary,
            "the two classes must not choose the same cell"
        );
        let from_post = |cell: [f32; 2]| plane_distance(cell, owner);
        assert!(
            from_post(patrol) > from_post(stationary),
            "the patrol leaves its point ({patrol:?}), the guard stays on it ({stationary:?})"
        );
        assert!(
            from_post(stationary) == 0.0,
            "the guard's own cell is in the disc and wins outright: {stationary:?}"
        );
    }

    // -- M12 (P1-17): the walking classes' candidate RADIUS ---------------------------------

    /// The `2*pi` sweep costs exactly `8` MP on the shipped data, and the assertion that matters is
    /// the second one: the IMAGE's own built-in threshold gives `5`, not `4` and not `8`. So a port
    /// that hardcoded "a full circle is 8 MP" would be recording a property of `unit_inv.txt`, not
    /// of the engine.
    #[test]
    fn a_full_sweep_costs_eight_mp_on_shipped_data_and_five_on_the_images_own_default() {
        let shipped = 90.0_f32 * (std::f32::consts::PI / 360.0);
        assert_eq!(angle_mp(std::f32::consts::TAU, shipped), 8);
        // `0x703F64`'s built-in `0x3FC90FDA`, one ULP BELOW f32 `pi/2`.
        let image_default = f32::from_bits(0x3FC9_0FDA);
        assert_eq!(angle_mp(std::f32::consts::TAU, image_default), 5);
        // ...and the neighbouring exact `pi/2` would have given 4, which is what makes the ULP
        // matter rather than being trivia.
        assert_eq!(
            angle_mp(std::f32::consts::TAU, std::f32::consts::FRAC_PI_2),
            4
        );
    }

    /// `sub_5B56C0`'s own three answers: `mp < 1` short-circuits before the divide, the division is
    /// signed and truncates toward zero, and a zero hex price does not fault.
    #[test]
    fn the_radius_is_a_signed_divide_with_the_engines_own_early_out() {
        assert_eq!(mp_radius_hexes(0, 4), 0);
        assert_eq!(mp_radius_hexes(-40, 4), 0, "`cmp edi, 1 / jge` comes first");
        assert_eq!(mp_radius_hexes(23, 4), 5);
        assert_eq!(mp_radius_hexes(3, 4), 0);
        assert_eq!(mp_radius_hexes(40, 0), 0, "the original would `#DE` here");
    }

    /// ⭐ **The regression this whole task exists to prevent**, at the arithmetic seam.
    ///
    /// `h_house`'s body #4: `94` MP, `4` MP per hex, a `s_service` shot priced at `56`. Without the
    /// reserve it would get a radius of `23` hexes and walk out of the fight; with it the ladder
    /// buys a cheaper shot and lands on `5`.
    #[test]
    fn the_reserve_is_what_keeps_a_patrolling_body_in_the_fight() {
        let naive = mp_radius_hexes(94, 4);
        assert_eq!(naive, 23, "this is the number that walked specops away");

        // Mode 0 = 56, mode 2 = 56/1.5 = 37, mode 1 = 56/2.5 = 22.
        let got = walk_candidate_radius(94, 8, 7, [56, 37, 22], 4);
        assert_eq!(
            got,
            WalkRadius {
                radius: 5,
                shot_reserved: true
            }
        );
        assert!(
            got.radius * 4 <= naive,
            "and by a wide margin, not by one hex: {} vs {naive}",
            got.radius
        );
    }

    /// The first rung already fits, so the ladder never runs: `94 - 8 - 7 - 4 = 75`, `75 / 4 = 18`.
    #[test]
    fn a_cheap_shot_is_reserved_at_full_price_and_the_ladder_is_skipped() {
        assert_eq!(
            walk_candidate_radius(94, 8, 7, [4, 3, 2], 4),
            WalkRadius {
                radius: 18,
                shot_reserved: true
            }
        );
    }

    /// All three rungs fail, so the shot reserve is handed back whole (`0x59FDF7`) and the flag says
    /// so -- the body walks with everything it has and no shot held for later.
    #[test]
    fn an_unaffordable_shot_is_dropped_outright_after_the_third_rung() {
        // 40 MP, sweep 8, pose 7 -> 25 to play with, against a 90/60/36 shot ladder.
        let got = walk_candidate_radius(40, 8, 7, [90, 60, 36], 4);
        assert_eq!(
            got,
            WalkRadius {
                radius: 6,
                shot_reserved: false
            },
            "25 / 4 = 6, with no shot reserved at all"
        );
    }

    /// A body too poor even to turn round chooses NO cell, which is `sub_59FD00`'s own
    /// `test eax, eax / je` -- not a radius of one.
    #[test]
    fn a_body_with_nothing_left_gets_no_disc_at_all() {
        let got = walk_candidate_radius(10, 8, 7, [0, 0, 0], 4);
        assert_eq!(got.radius, 0);
        assert!(candidate_disc((20, 20), got.radius, 57, 77).is_empty());
    }

    // -- M12 (P1-17): `AssaultHexComparator`'s two decided keys ------------------------------

    /// With nothing usable in the hands every key ties and the class IS its tail -- which is what
    /// the port did for all bodies before P1-17, so this pins the backward-compatible case.
    #[test]
    fn an_empty_handed_assault_body_is_still_exactly_the_five_metre_ring() {
        let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 20);
        for &(candidate, best) in &[
            ([4.0_f32, 0.0], [3.0_f32, 0.0]),
            ([9.0, 0.0], [7.0, 0.0]),
            ([4.0, 0.0], [9.0, 0.0]),
        ] {
            assert_eq!(
                comp.assault_prefers(candidate, best),
                comp.assault_standoff(candidate, best)
            );
        }
    }

    /// K1: a grenadier prefers the cell it can actually reach from, and only when exactly ONE of
    /// the two is in reach. `strength 30 / 3.3 = 9.09`, minus `1.0`, so the reach is `8.09`.
    #[test]
    fn a_grenadier_decides_on_whether_the_throw_reaches_at_all() {
        let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 20).with_armament(
            AssaultArmament::Grenade {
                throw_distance: 30.0 / 3.3,
            },
            10.0,
        );
        // In reach vs out of reach -> the one in reach wins, whichever side it is on...
        assert!(comp.assault_prefers([8.0, 0.0], [9.0, 0.0]));
        assert!(!comp.assault_prefers([9.0, 0.0], [8.0, 0.0]));
        // ...and with BOTH in reach the key ties and the `5.0` ring decides, which prefers the
        // FARTHER of two cells inside it.
        assert!(comp.assault_prefers([4.0, 0.0], [3.0, 0.0]));
        assert_eq!(
            comp.assault_prefers([4.0, 0.0], [3.0, 0.0]),
            comp.assault_standoff([4.0, 0.0], [3.0, 0.0])
        );
    }

    /// K2: it is DAMAGE AT THE DISTANCE, not "in range / out of range".
    ///
    /// `R = 40`, `W = 21` (`heavy_shot`), `damage_fall_off_factor = 10`, `ai_min_damage = 0.5`:
    /// `40 - d*2.1 > 20` holds while `d < 9.52`. So the key changes hands at `9.52` -- a number
    /// that appears in NO range column anywhere, which is the whole point.
    #[test]
    fn a_shotgunner_decides_on_damage_left_at_that_distance_not_on_range() {
        let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 40).with_armament(
            AssaultArmament::Firearm {
                damage: 40,
                falloff: 21.0,
            },
            10.0,
        );
        assert!(comp.assault_prefers([9.0, 0.0], [10.0, 0.0]));
        assert!(!comp.assault_prefers([10.0, 0.0], [9.0, 0.0]));
        // The crossing point is `9.52` and NOT this comparator's own `range` (`40`, `39` after
        // `effective_range`), which is what "not an effective-range test" means concretely: two
        // cells the range gate calls identical are split by this key.
        assert!(comp.assault_prefers([8.0, 0.0], [11.0, 0.0]));
        assert!(!comp.assault_prefers([11.0, 0.0], [8.0, 0.0]));
        // Both still worth shooting from -> the key ties and the ring decides, and INSIDE the ring
        // the ring prefers the FARTHER cell -- the opposite habit to the key's.
        assert!(comp.assault_prefers([4.0, 0.0], [3.0, 0.0]));
        assert!(!comp.assault_prefers([3.0, 0.0], [4.0, 0.0]));
    }

    /// A cartridge with no falloff forces BOTH K2 flags to `1` (`0x5B3366 jnp 0x5B34BC`), i.e. a
    /// tie -- so 58 of the 61 shipped cartridges leave the ring in charge.
    ///
    /// This is the assertion to read first if key K2 ever looks like it "does nothing".
    #[test]
    fn a_cartridge_with_no_falloff_ties_the_key_and_leaves_the_ring_in_charge() {
        let comp = HexComparator::new([0.0, 0.0], [0.0, 0.0], 40).with_armament(
            AssaultArmament::Firearm {
                damage: 40,
                falloff: 0.0,
            },
            10.0,
        );
        for &(candidate, best) in &[([9.0_f32, 0.0], [10.0_f32, 0.0]), ([4.0, 0.0], [3.0, 0.0])] {
            assert_eq!(
                comp.assault_prefers(candidate, best),
                comp.assault_standoff(candidate, best)
            );
        }
    }

    /// ⭐ The behaviour the recon report asked for by eye, asserted instead: a pistol and a rifle at
    /// the same stand-off do NOT stop in the same place, because the pistol's damage falls off
    /// four times faster.
    #[test]
    fn a_pistol_and_a_rifle_stop_at_different_distances() {
        let cells: Vec<[f32; 2]> = (1_i8..=20).map(|x| [f32::from(x), 0.0]).collect();
        let armed = |damage, falloff| {
            HexComparator::new([0.0, 0.0], [0.0, 0.0], 40)
                .with_armament(AssaultArmament::Firearm { damage, falloff }, 10.0)
        };
        let pick = |comp: HexComparator| {
            pick_best(&cells, |c, b| {
                comp.prefers(HexComparatorKind::Assault, c, b)
            })
            .expect("a winner always exists")
        };
        let pistol = pick(armed(20, 21.0));
        let rifle = pick(armed(60, 5.0));
        assert!(
            pistol[0] < rifle[0],
            "the pistol must close in: pistol {pistol:?} vs rifle {rifle:?}"
        );
    }

    /// The filter drops exactly the cells the pass field never reached, and its `strict` flag is a
    /// declared no-op -- passing `true` must not remove anything extra, because what `+52` means
    /// has not been read.
    #[test]
    fn the_filter_keeps_the_reachable_cells_and_strict_changes_nothing_yet() {
        let cells = [(1_usize, 1_usize), (2, 2), (3, 3)];
        let reachable = |cell: (usize, usize)| cell.0 != 2;
        assert_eq!(
            keep_reachable(&cells, reachable, false),
            vec![(1, 1), (3, 3)]
        );
        assert_eq!(
            keep_reachable(&cells, reachable, true),
            keep_reachable(&cells, reachable, false),
            "`+52` is unread, so `strict` must not invent a rejection"
        );
    }

    // -- KDR-131 волна C: PatrolEnemyNode (`sub_59F910`) --------------------------------------

    /// Спека §2.2: «Патруль — НЕ Fixed с флагом». Из любого состояния, на любые входы,
    /// машина не выдаёт ни sweep'а (LookRound у патруля нет), ни возврата на пост
    /// (Return2Base тоже нет) — и всегда остаётся в своей таблице.
    #[test]
    fn the_patrol_machine_never_sweeps_and_never_walks_home() {
        const ALL_PATROL: [PatrolState; 8] = [
            PatrolState::Patrol,
            PatrolState::Attack,
            PatrolState::WeaponSearch,
            PatrolState::ThingTake,
            PatrolState::WeaponTake,
            PatrolState::Cure,
            PatrolState::Pursuit,
            PatrolState::Stopped,
        ];
        for bits in 0_u32..256 {
            let make = || {
                inputs(|i| {
                    i.in_combat = true;
                    i.can_act = true;
                    i.has_usable_weapon = bits & 1 != 0;
                    i.has_grenade = bits & 2 != 0;
                    i.target_found = bits & 4 != 0;
                    i.aimed_at_target = bits & 8 != 0;
                    i.shot_at = bits & 16 != 0;
                    i.enemy_reported = bits & 32 != 0;
                    i.wounded_ally = (bits & 64 != 0).then_some(3);
                    i.has_medikit = bits & 128 != 0;
                    i.target_hex = Some(9);
                })
            };
            for start in ALL_PATROL {
                let mut node = PatrolNode::new();
                node.set_state(start);
                node.set_patrol_target(Some(5));
                node.set_patient(Some(3));
                node.tick(&make());
                assert!(
                    ALL_PATROL.contains(&node.state()),
                    "{start:?} on bits {bits} left the table"
                );
                if start != PatrolState::Stopped {
                    assert_ne!(
                        // LookRound/Return2Base в enum патруля не существуют — само
                        // перечисление и есть проверка; здесь ловим обратную регрессию:
                        // ни один обработчик сам не ставит стоп (его пишет только слот 8).
                        node.state(),
                        PatrolState::Stopped,
                        "{start:?} on bits {bits} stopped itself"
                    );
                }
            }
        }
    }

    /// thinkPatrol: гейт вооружённости — «нет гранаты И нет годного оружия» (5B7900+5B77E0);
    /// одни гранаты вооружают, охотиться не идём.
    #[test]
    fn a_grenade_alone_keeps_the_patrol_from_weapon_hunting() {
        let mut grenade_only = PatrolNode::new();
        grenade_only.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = false;
            i.has_grenade = true;
            i.target_found = false;
        }));
        assert_eq!(grenade_only.state(), PatrolState::Patrol);

        let mut unarmed = PatrolNode::new();
        unarmed.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = false;
            i.has_grenade = false;
        }));
        assert_eq!(
            unarmed.state(),
            PatrolState::WeaponSearch,
            "надо искать пушку!"
        );
    }

    /// thinkPatrol: «нужно лечить» — раненый + аптечка; снятие пациента, когда мир больше
    /// не называет его раненым или аптечки нет.
    #[test]
    fn the_patrol_cure_gate_needs_ally_and_medikit_and_releases_the_patient() {
        let mut node = PatrolNode::new();
        node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.wounded_ally = Some(7);
            i.has_medikit = true;
        }));
        assert_eq!(node.state(), PatrolState::Cure);
        assert_eq!(node.patient(), Some(7));

        // thinkCure: пациент выздоровел (мир молчит) -> снять, state 0.
        node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.has_medikit = true;
        }));
        assert_eq!(node.state(), PatrolState::Patrol);
        assert_eq!(node.patient(), None, "+56 = 0");

        // thinkCure: аптечка кончилась -> тот же выход, пациент не берётся.
        let mut no_kit = PatrolNode::new();
        no_kit.set_state(PatrolState::Cure);
        no_kit.set_patient(Some(7));
        no_kit.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.wounded_ally = Some(7);
            i.has_medikit = false;
        }));
        assert_eq!(no_kit.state(), PatrolState::Patrol);
        assert_eq!(no_kit.patient(), None);
    }

    /// thinkThingTake: предмет классов 35 переписывает точку (+80/+84) и уводит в сбор;
    /// код 7 не меняет состояние (точка сбора переживает ход).
    #[test]
    fn the_patrol_rally_survives_out_of_move_points_but_not_empty_ground() {
        let mut node = PatrolNode::new();
        node.set_state(PatrolState::ThingTake);
        node.set_patrol_target(Some(400));
        let ticked = node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.interrupt = Interrupt::OutOfMovePoints;
        }));
        assert_eq!(node.state(), PatrolState::ThingTake, "код 7: только фаза 3");
        assert!(ticked.turn_spent);

        // Пустая земля (item_site None, точки нет) -> state 0.
        let mut done = PatrolNode::new();
        done.set_state(PatrolState::ThingTake);
        done.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
        }));
        assert_eq!(done.state(), PatrolState::Patrol);
    }

    /// thinkAttack патруля: цель скрылась — ПОГОНЯ по последней позиции, не «на базу»
    /// (у класса такого состояния нет вовсе).
    #[test]
    fn a_patrol_losing_the_target_chases_instead_of_walking_home() {
        let mut node = PatrolNode::new();
        node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = true;
            i.target_hex = Some(200);
        }));
        assert_eq!(node.state(), PatrolState::Attack);
        let ticked = node.tick(&inputs(|i| {
            i.in_combat = true;
            i.can_act = true;
            i.has_usable_weapon = true;
            i.target_found = false;
        }));
        assert_eq!(node.state(), PatrolState::Pursuit);
        assert_eq!(node.patrol_target(), Some(200), "+80/+84 = +92/+96");
        assert!(!ticked.turn_spent, "фаза 2 — ход продолжается");
    }

    /// Слоты стопа vtable `0x6960B8`: `sub_59FAC0` пишет 7 (6 занята thinkPursuit),
    /// `sub_59FB00` отвечает `state == 7 && activity == 0`.
    #[test]
    fn the_patrol_stop_slot_writes_seven_not_six() {
        let mut node = PatrolNode::new();
        node.stop();
        assert_eq!(node.state(), PatrolState::Stopped);
        assert!(node.is_stopped(false));
        assert!(
            !node.is_stopped(true),
            "активность ещё играет — не «остановлен»"
        );
    }
}

#[cfg(test)]
mod civilian_tests {
    use super::*;
    use crate::logic::checkpoints::CheckPoint;

    /// One civilian's world, staged as plain numbers. The two draw queues are consumed in order and
    /// fall back to `0` / `1.0` once exhausted, so a test only has to spell out the draws it cares
    /// about.
    #[derive(Debug)]
    struct FakeWorld {
        ints: Vec<u32>,
        int_at: usize,
        reals: Vec<f32>,
        real_at: usize,
        here: Option<usize>,
        point: Option<CheckPoint>,
        redraws: u32,
        walks: Vec<usize>,
        unreachable: Vec<usize>,
        turns: Vec<f32>,
        range: i32,
        wander_budget: i32,
        weapon_nearby: bool,
        loaded_weapon: bool,
        hostile: Option<usize>,
        shots: Vec<usize>,
        away: [f32; 3],
        flee_cell: Option<usize>,
        offset_cell: Option<usize>,
        interest: Option<usize>,
        /// KDR-131 волна D: ответ охоты state `9` — лежащий ствол взят в руки.
        take_ground_weapon: bool,
        /// `sub_516A10(character, 1) != 0` -- a weapon in the hands, loaded or not.
        has_weapon: bool,
        /// Whether `sub_599EA0`'s own-container scan finds matching ammunition.
        reloadable: bool,
        /// Every `sub_545F70` this tick made, in order.
        gaits: Vec<Gait>,
        reloads: u32,
    }

    impl Default for FakeWorld {
        fn default() -> Self {
            Self {
                ints: Vec::new(),
                int_at: 0,
                reals: Vec::new(),
                real_at: 0,
                here: Some(10),
                point: Some(CheckPoint {
                    cell: 42,
                    facing_radians: 2.5,
                    wait: false,
                }),
                redraws: 0,
                walks: Vec::new(),
                unreachable: Vec::new(),
                turns: Vec::new(),
                // Comfortably over both thresholds, so a default civilian has something to do.
                range: 6,
                wander_budget: 6,
                weapon_nearby: false,
                loaded_weapon: false,
                hostile: None,
                shots: Vec::new(),
                away: [1.0, 0.0, 0.0],
                flee_cell: Some(77),
                offset_cell: Some(88),
                interest: None,
                take_ground_weapon: false,
                has_weapon: false,
                reloadable: false,
                gaits: Vec::new(),
                reloads: 0,
            }
        }
    }

    impl CivilianWorld for FakeWorld {
        fn roll_int(&mut self, _n: u32) -> u32 {
            let drawn = self.ints.get(self.int_at).copied().unwrap_or(0);
            self.int_at += 1;
            drawn
        }
        fn roll_real(&mut self) -> f32 {
            let drawn = self.reals.get(self.real_at).copied().unwrap_or(1.0);
            self.real_at += 1;
            drawn
        }
        fn here(&self) -> Option<usize> {
            self.here
        }
        fn point(&mut self) -> Option<CheckPoint> {
            self.point
        }
        fn next_point(&mut self) {
            self.redraws += 1;
        }
        fn walk_to(&mut self, cell: usize) -> bool {
            if self.unreachable.contains(&cell) {
                return false;
            }
            self.walks.push(cell);
            true
        }
        fn turn_to(&mut self, facing: f32) -> bool {
            self.turns.push(facing);
            true
        }
        fn range(&self) -> i32 {
            self.range
        }
        fn wander_budget(&self) -> i32 {
            self.wander_budget
        }
        fn weapon_nearby(&self) -> bool {
            self.weapon_nearby
        }
        fn loaded_weapon(&self) -> bool {
            self.loaded_weapon
        }
        fn has_weapon(&self) -> bool {
            self.has_weapon || self.loaded_weapon
        }
        fn reload(&mut self) -> bool {
            self.reloads += 1;
            self.reloadable
        }
        fn set_gait(&mut self, gait: Gait) {
            self.gaits.push(gait);
        }
        fn hostile_in_sight(&self, factions: u32) -> Option<usize> {
            (factions != 0).then_some(self.hostile).flatten()
        }
        fn shoot(&mut self, target: usize) -> bool {
            self.shots.push(target);
            true
        }
        fn away_from(&self, _target: usize) -> Option<[f32; 3]> {
            Some(self.away)
        }
        fn flee_cell(&self, _away: [f32; 3], _range: i32) -> Option<usize> {
            self.flee_cell
        }
        fn cell_offset(&self, _dx: i32, _dy: i32) -> Option<usize> {
            self.offset_cell
        }
        fn interest_cell(&mut self) -> Option<usize> {
            self.interest
        }
        fn take_ground_weapon(&mut self) -> bool {
            // Взятый ствол появляется в руках: следующий проход state `9` читает «вооружён».
            if self.take_ground_weapon {
                self.has_weapon = true;
            }
            self.take_ground_weapon
        }
    }

    /// A hit from the player's faction, with nothing to pick up.
    fn shot_by_player() -> CivilianAttacker {
        CivilianAttacker {
            faction: 4,
            away: [0.0, -1.0, 0.0],
            weapon_nearby: false,
        }
    }

    /// The default path of an idle civilian, all of it in ONE tick: the root decides, `8` loses its
    /// 40% roll (there is nothing to walk to anyway), `3` takes the point out of `CheckPoints` and
    /// walks, and the node parks in `5` waiting to arrive.
    #[test]
    fn an_idle_civilian_goes_root_interest_route_and_parks_in_arrived() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld::default();
        let ticked = node.tick(&mut world, false, true);

        assert_eq!(world.walks, vec![42]);
        assert_eq!(node.state(), CivilianState::Arrived);
        assert_eq!(node.last_act(), Some(CivilianAct::Walk));
        assert!(
            !ticked.turn_spent,
            "`sub_599020` returns 0 and never reaches case 1"
        );
        assert_eq!(ticked.fraction, 0.0);
    }

    /// `sub_598EB0`'s own budget gate: at or below `3` the node goes to case `1`, and case `1` is
    /// the ONLY place `*a2 = 1` is written -- so ending the turn costs a second frame.
    #[test]
    fn a_civilian_with_no_budget_left_spends_its_turn_on_the_frame_after() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld {
            wander_budget: CIVILIAN_IDLE_MIN_BUDGET,
            ..FakeWorld::default()
        };

        let first = node.tick(&mut world, false, true);
        assert_eq!(node.state(), CivilianState::Done);
        assert!(!first.turn_spent, "state 1 has not been dispatched yet");
        assert!(world.walks.is_empty());

        let second = node.tick(&mut world, false, true);
        assert!(second.turn_spent);
        assert_eq!(second.fraction, 1.0);
        assert_eq!(node.state(), CivilianState::Root, "case 1 rewinds to 0");
    }

    /// ⭐ The headline of the class: **a civilian learns that a fight is happening only by being
    /// shot**, and what it then does is RUN -- its own state `4`, not the panic table (which
    /// `sub_5834E0` forces to `normal` for faction `8`) and not `Mood::Fleeing`.
    #[test]
    fn being_shot_makes_a_civilian_run_along_the_stored_vector() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld::default();
        node.on_hit(&mut world, Some(shot_by_player()));

        assert_eq!(node.hostile_factions(), 4, "the shooter's faction is kept");
        assert_eq!(node.scared_ticks(), CIVILIAN_SCARED_TICKS);
        assert_eq!(
            world.gaits,
            vec![Gait::Run],
            "`sub_545F70(.., 1)` -- being shot makes the body RUN"
        );

        node.tick(&mut world, false, true);
        assert_eq!(
            world.walks,
            vec![77],
            "the projection off the stored vector is what it runs to"
        );
        assert_eq!(node.state(), CivilianState::Done);
    }

    /// The same hit with a weapon within reach takes the OTHER half of `2 * sub_597BA0(this) + 4`:
    /// the alarm is never raised at all, so the root reaches its grudge test and goes to `6`.
    #[test]
    fn a_civilian_that_can_reach_a_weapon_shoots_back_instead_of_running() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld {
            weapon_nearby: true,
            loaded_weapon: true,
            hostile: Some(9),
            ..FakeWorld::default()
        };
        node.on_hit(
            &mut world,
            Some(CivilianAttacker {
                weapon_nearby: true,
                ..shot_by_player()
            }),
        );

        node.tick(&mut world, false, true);
        assert_eq!(world.shots, vec![9], "state 6 queues the attack");
        assert_eq!(
            node.state(),
            CivilianState::Flee,
            "and `sub_598550` leaves for state 4, not for itself"
        );
    }

    /// An unarmed civilian with a grudge falls `6 -> 9 -> 8` and ends up walking its route, which
    /// is the whole of what this port reproduces of the ammunition state.
    #[test]
    fn an_unarmed_civilian_with_a_grudge_falls_through_ammo_to_the_route() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld::default();
        // A grudge without an alarm: the root's second decision, `2 * (mask == 0) + 6`.
        node.on_hit(
            &mut world,
            Some(CivilianAttacker {
                weapon_nearby: true,
                ..shot_by_player()
            }),
        );
        node.tick(&mut world, false, true);

        assert_eq!(world.walks, vec![42], "it walked its route point after all");
        assert_eq!(node.state(), CivilianState::Arrived);
    }

    /// `+40` counts ten ticks of running down and the tenth puts the body back on a walk --
    /// `0x00598ad9 mov [edi+0x28], 0xA` against `0x00598f28 dec ecx / jg`.
    ///
    /// The hit is delivered with no attacker on purpose: that is the branch where the engine
    /// writes the counter and the gait and then returns, so the alarm is never raised and the root
    /// reaches its counter every tick instead of diverting into state `4`.
    #[test]
    fn a_civilian_stops_running_exactly_ten_ticks_after_it_was_shot() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld {
            // At the threshold, so every tick ends in case `1` and the root is re-entered.
            wander_budget: CIVILIAN_IDLE_MIN_BUDGET,
            ..FakeWorld::default()
        };
        node.on_hit(&mut world, None);
        assert_eq!(world.gaits, vec![Gait::Run]);
        assert_eq!(node.scared_ticks(), CIVILIAN_SCARED_TICKS);

        // Two frames per decrement: the root ends in case `1`, and case `1` is a frame of its own.
        for _ in 0..(2 * (CIVILIAN_SCARED_TICKS - 1)) {
            node.tick(&mut world, false, true);
        }
        assert_eq!(node.scared_ticks(), 1);
        assert_eq!(world.gaits, vec![Gait::Run], "still running on the ninth");

        node.tick(&mut world, false, true);
        assert_eq!(node.scared_ticks(), 0);
        assert_eq!(
            world.gaits,
            vec![Gait::Run, Gait::Walk],
            "`sub_545F70(.., 2)` on the tick the counter reaches zero"
        );

        node.tick(&mut world, false, true);
        node.tick(&mut world, false, true);
        assert_eq!(
            world.gaits,
            vec![Gait::Run, Gait::Walk],
            "and never again -- the engine's `test ecx, ecx / je` skips a zero counter"
        );
    }

    /// State `9`'s middle branch: an EMPTY weapon in the hands is reloaded out of the body's own
    /// stacks, and the node parks in `10` without re-dispatching.
    #[test]
    fn a_civilian_with_an_empty_weapon_reloads_and_ends_its_frame() {
        let mut node = CivilianNode::new();
        node.set_state(CivilianState::Ammo);
        let mut world = FakeWorld {
            has_weapon: true,
            loaded_weapon: false,
            reloadable: true,
            ..FakeWorld::default()
        };

        let first = node.tick(&mut world, false, true);
        assert_eq!(world.reloads, 1);
        assert_eq!(node.state(), CivilianState::ReloadCooldown);
        assert!(
            !first.turn_spent,
            "`sub_599EA0`'s reload branch returns 0 -- the frame ends without case 1"
        );
        assert!(world.walks.is_empty(), "reloading queues no activity");

        // The magazine is full now, so `10 -> 9 -> 0` runs through in one frame and the root gets
        // on with the body's day.
        world.loaded_weapon = true;
        node.tick(&mut world, false, true);
        assert_eq!(
            world.reloads, 1,
            "the cooldown does not reload a second time"
        );
        assert_eq!(node.state(), CivilianState::Arrived);
    }

    /// The same state with nothing to load falls out on the engine's own tail, state `8`.
    #[test]
    fn a_civilian_with_nothing_to_load_falls_out_of_the_ammo_state() {
        let mut node = CivilianNode::new();
        node.set_state(CivilianState::Ammo);
        let mut world = FakeWorld {
            has_weapon: true,
            reloadable: false,
            ..FakeWorld::default()
        };

        node.tick(&mut world, false, true);
        assert_eq!(world.reloads, 1);
        assert_eq!(
            world.walks,
            vec![42],
            "8 loses its roll, 3 walks the route point"
        );
        assert_eq!(node.state(), CivilianState::Arrived);
    }

    /// KDR-131 волна D: ветка «оружия нет вовсе» (`sub_599EA0`, else) — достижимый лежащий
    /// ствол берётся В РУКИ, ветка отвечает 1 и машина ПЕРЕЗАХОДИТ в state `9` тем же тиком;
    /// следующий проход уже читает «вооружён, но пуст» и пытается перезарядить взятое.
    #[test]
    fn an_unarmed_civilian_hunts_a_reachable_ground_weapon() {
        let mut node = CivilianNode::new();
        node.set_state(CivilianState::Ammo);
        let mut world = FakeWorld {
            take_ground_weapon: true,
            reloadable: true,
            ..FakeWorld::default()
        };
        let ticked = node.tick(&mut world, false, true);
        assert_eq!(
            node.last_act(),
            Some(CivilianAct::TakeWeapon),
            "охота отметила взятый ствол"
        );
        assert_eq!(
            world.reloads, 1,
            "взятым стволом машина занялась тем же тиком"
        );
        assert_eq!(
            node.state(),
            CivilianState::ReloadCooldown,
            "перезарядка взятого ствола оставляет узел в 10"
        );
        assert!(!ticked.turn_spent, "ветка перезарядки кадр не сдаёт");
        assert!(world.walks.is_empty(), "охота не строит маршрута");
    }

    /// ...а когда на земле ничего нет — машина проваливается в state `8` тем же тиком
    /// (поиск вещи -> маршрут), как у оригинала.
    #[test]
    fn an_unarmed_civilian_with_no_ground_weapon_goes_to_the_interest_state() {
        let mut node = CivilianNode::new();
        node.set_state(CivilianState::Ammo);
        let mut world = FakeWorld::default();
        node.tick(&mut world, false, true);
        assert_eq!(node.state(), CivilianState::Arrived, "8 -> 3 -> маршрут");
        assert_ne!(node.last_act(), Some(CivilianAct::TakeWeapon));
    }

    /// Two hits from two factions OR into one mask -- `*(this+56) |= sub_516670(a2)`.
    #[test]
    fn grudges_accumulate_rather_than_replace() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld::default();
        node.on_hit(&mut world, Some(shot_by_player()));
        node.on_hit(
            &mut world,
            Some(CivilianAttacker {
                faction: 2,
                ..shot_by_player()
            }),
        );
        assert_eq!(node.hostile_factions(), 4 | 2);
    }

    /// `sub_599020`'s retry structure: one attempt per `sub_510C20(6) + 1`, and between attempts
    /// `sub_510C20(11)` fresh points. Staged with an unreachable point so every attempt fails.
    #[test]
    fn an_unreachable_route_point_is_retried_and_redrawn_the_engines_number_of_times() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld {
            // `sub_510C20(6)` -> 2, so three attempts; then `sub_510C20(11)` -> 4 redraws each.
            ints: vec![2, 4, 4, 4],
            unreachable: vec![42],
            ..FakeWorld::default()
        };

        node.tick(&mut world, false, true);
        assert!(world.walks.is_empty());
        assert_eq!(world.redraws, 12, "three attempts, four redraws each");
        assert_eq!(node.state(), CivilianState::Done);
    }

    /// State `5` arms the pause ONLY when the point asked for one, and state `2` counts it down.
    /// `CircleCheckPoints` never asks, which is why the shipped `randomNPC` civilians never pause
    /// -- the code is live, the DATA is what withholds it.
    #[test]
    fn the_pause_is_armed_by_the_points_own_flag_and_counted_down_by_state_two() {
        let mut node = CivilianNode::new();
        node.set_state(CivilianState::Arrived);
        let mut world = FakeWorld {
            here: Some(42),
            // `sub_510C20(5)` -> 2, so the pause is 3 ticks.
            ints: vec![2],
            point: Some(CheckPoint {
                cell: 42,
                facing_radians: 2.5,
                wait: true,
            }),
            ..FakeWorld::default()
        };

        node.tick(&mut world, false, true);
        assert_eq!(world.turns, vec![2.5], "it turns onto the point's heading");
        assert_eq!(node.wait_counter(), 3);

        // 1 (spend the turn) -> 0 -> 2 -> 1: the counter drops by one per turn.
        node.tick(&mut world, false, true);
        node.tick(&mut world, false, true);
        assert_eq!(node.wait_counter(), 2);
    }

    /// ...and the same arrival with the flag clear arms nothing at all.
    #[test]
    fn a_circle_point_arms_no_pause() {
        let mut node = CivilianNode::new();
        node.set_state(CivilianState::Arrived);
        let mut world = FakeWorld {
            here: Some(42),
            ints: vec![2],
            ..FakeWorld::default()
        };
        node.tick(&mut world, false, true);
        assert_eq!(node.wait_counter(), 0);
    }

    /// `sub_5993A0`'s only numeric budget test in the whole class. Below `2` the state hands the
    /// turn back IN THE SAME TICK -- it returns `1`, so case `1` runs immediately.
    #[test]
    fn a_civilian_too_poor_to_run_gives_the_turn_back_in_the_same_tick() {
        let mut node = CivilianNode::new();
        node.set_state(CivilianState::Flee);
        let mut world = FakeWorld {
            range: CIVILIAN_FLEE_MIN_RANGE - 1,
            ..FakeWorld::default()
        };

        let ticked = node.tick(&mut world, false, true);
        assert!(world.walks.is_empty());
        assert!(
            ticked.turn_spent,
            "`return 1` re-dispatches straight into case 1"
        );
    }

    /// The flee fallback: with the projection refused, the random offset is tried up to
    /// `sub_510C20(6) + 1` times, and the draw order is `int, int, real, real` per attempt.
    #[test]
    fn a_refused_projection_falls_back_to_the_random_offset() {
        let mut node = CivilianNode::new();
        node.set_state(CivilianState::Flee);
        let mut world = FakeWorld {
            flee_cell: None,
            ..FakeWorld::default()
        };
        node.on_hit(&mut world, Some(shot_by_player()));

        node.tick(&mut world, false, true);
        assert_eq!(world.walks, vec![88], "the offset cell, not the projection");
    }

    /// The 40% gate of state `8`, both ways, against the constant read out of the image.
    #[test]
    fn the_interest_walk_is_taken_below_the_threshold_and_refused_above_it() {
        let mut lucky = CivilianNode::new();
        let mut world = FakeWorld {
            interest: Some(64),
            reals: vec![CIVILIAN_INTEREST_CHANCE],
            ..FakeWorld::default()
        };
        lucky.tick(&mut world, false, true);
        assert_eq!(world.walks, vec![64]);
        assert_eq!(lucky.state(), CivilianState::Comment);

        let mut unlucky = CivilianNode::new();
        let mut world = FakeWorld {
            interest: Some(64),
            // One ulp above the threshold: `ja` is taken and the branch is refused.
            reals: vec![f32::from_bits(CIVILIAN_INTEREST_CHANCE.to_bits() + 1)],
            ..FakeWorld::default()
        };
        unlucky.tick(&mut world, false, true);
        assert_eq!(world.walks, vec![42], "it walks its route point instead");
    }

    /// The combat gate, in the same place and with the same answer the two combat leaves give.
    #[test]
    fn out_of_combat_the_switch_is_not_entered_at_all() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld::default();
        let ticked = node.tick(&mut world, false, false);
        assert_eq!(ticked.fraction, 1.0);
        assert!(ticked.turn_spent);
        assert_eq!(ticked.steps, 0);
        assert!(world.walks.is_empty());
        assert_eq!(
            node.state(),
            CivilianState::Root,
            "not one field was touched"
        );
    }

    /// An activity still playing means no switch either -- the dispatcher's preamble.
    #[test]
    fn a_playing_activity_stops_the_dispatcher_before_the_switch() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld::default();
        let ticked = node.tick(&mut world, true, true);
        assert_eq!(ticked.fraction, 0.0);
        assert!(!ticked.turn_spent);
        assert!(world.walks.is_empty());
    }

    /// ⚠️ The trap. `sub_59ADE0` writes `11`, and the engine's own `default` arm then spins inside
    /// `tick` forever because `bl` is still `1`. This port leaves the loop instead, and the caller
    /// stops asking (`sub_59AE40`).
    #[test]
    fn a_finished_node_leaves_the_loop_instead_of_hanging_the_way_the_engine_would() {
        let mut node = CivilianNode::new();
        let mut world = FakeWorld::default();
        node.stop();
        assert_eq!(node.state(), CivilianState::Finished);
        assert!(node.is_stopped(false));
        assert!(
            !node.is_stopped(true),
            "an activity still playing is not idle"
        );

        let ticked = node.tick(&mut world, false, true);
        assert_eq!(ticked.steps, 1, "one dispatch, then out");
        assert!(world.walks.is_empty());
    }
}
