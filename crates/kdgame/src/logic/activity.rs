//! M8: an ACTIVITY -- the object a turn is actually made of.
//!
//! The original does not "compute a turn and then apply it". A node that decides to move, turn or
//! shoot builds an activity, hands it to the body and gives up the frame; the activity is ticked
//! every frame afterwards and answers, itself, whether it is still playing. Everything else in the
//! turn cycle -- the progress bar, the interrupt codes, the camera -- hangs off that one contract.
//!
//! # The contract, off the disassembler
//!
//! An activity is a C++ object whose **slot 1 is the tick**. The caller (`sub_5B8750`, disassembled
//! at `0x5B8757..0x5B8788`) does exactly this:
//!
//! ```text
//! mov ecx, [node+0x10]      ; the activity
//! push 1                    ; the tick's only argument
//! call [vtable+4]           ; SLOT 1
//! test al, al
//! jne  still_playing        ; non-zero: it is still playing, the frame is spent
//! ; zero: it finished --
//! call sub_559A40           ; detach the observer (node+0x20)
//! call [vtable+0] with 1    ; destructor WITH delete
//! mov  [node+0x10], 0
//! ```
//!
//! So: **one virtual method, a `bool` return, and the owner deletes on `false`.** That is the whole
//! interface, and [`Activity`] is it.
//!
//! The class hierarchy is `Activity` (slot 0 dtor, slot 1 pure virtual) -> `BaseActivity` (adds
//! slot 2) -> the concrete ones. Ten of them ship, all taken from the RTTI vtable dump:
//!
//! | class | vtable | tick |
//! |---|---|---|
//! | `MoveActivity` | `0x697E8C` | `sub_5BB8B0` |
//! | `ShootActivity` | `0x697ED4` | `sub_5BBE30` |
//! | `RotateActivity` | `0x697F50` | `sub_5BCBC0` |
//! | `ThrowActivity` | `0x697F38` | `sub_5BC8F0` |
//! | `UseActivity` | `0x697E64` | `sub_5BB470` |
//! | `LandingActivity` | `0x697F60` | `sub_5BCFE0` |
//! | `ShipmentActivity` | `0x697F70` | `sub_5BD230` |
//! | `PoL::MultiMoveActivity` | `0x697F80` | `sub_5BD7A0` |
//! | `PoL::ParMoveActivity` | `0x6981EC` | `sub_5C1520` |
//! | `ActivityStatusSender` | `0x6981E0` | `sub_5C12B0` |
//!
//! # The camera is NOT a gate on playing
//!
//! `sub_5AD870` builds a decorator chain out of flag bits and then asks the `AIUtilsDetail::CameramanImp`
//! singleton (`sub_52B850`) for a focus object, which becomes the activity's fifth constructor
//! argument (`sub_5BB5D0`; the argument order was taken off the disassembler because Hex-Rays lost
//! the `this` pointer and showed five arguments where there are six).
//!
//! That factory (`sub_52AB50`) returns `nullptr` whenever the hidden-movement matcher refuses, and
//! the ONLY consequence is that the constructor skips one call -- the focus object's slot 2. The
//! activity is still queued, still ticked, still reports busy. **A hidden turn is played in full;
//! the engine simply does not point the camera at it.** See [`camera_focus`].
//!
//! # Evidence
//!
//! Disassembler: the tick contract above, and the constructor's argument order. Data (the RTTI
//! vtable dump `vtables.tsv`): the ten classes and their tick addresses. Bytes read out of the
//! image: every constant in this module. Everything else -- how the port arranges these pieces --
//! is the port's own and says so.

/// How close a body's facing must be to the angle it wants before the original stops turning and
/// acts.
///
/// **Bytes, not the decompiler:** VA `0x7088D0` = `50 77 d6 3d` = `0.104_719_76` = π/30 = **6
/// degrees**. `thinkAttack` tests `fabs(wanted - current) < this` before shooting and, when it
/// fails, queues a `RotateActivity` instead of the shot; `thinkLookRound` uses the same value to
/// decide a sweep leg is over.
pub const AIM_EPSILON: f32 = 0.104_719_76;

/// The first leg of the three-step look-round sweep, added to the body's facing when the sweep
/// begins.
///
/// **Bytes:** VA `0x69609C` = `92 0a 06 40` = `2.094_395_2` = 2π/3 = 120 degrees.
pub const SWEEP_FIRST_LEG: f32 = 2.094_395_2;

/// The second leg, added to the sweep's REMEMBERED start angle (not to the first leg's result):
/// 4π/3 = 240 degrees. The third leg returns to the remembered angle itself, which is why the sweep
/// costs three legs and not four.
pub const SWEEP_SECOND_LEG: f32 = 4.188_790_3;

/// How far `FixedEnemyNode` tells its neighbours it has seen an enemy.
///
/// **Bytes:** VA `0x697C20` = `00 00 08 42` = `34.0`. `thinkBase` passes it to `sub_596A40`, which
/// walks the sibling nodes, measures euclidean 3D distance and calls the neighbour's slot 9 -- the
/// "моя команда засекла врага!" path. ⚠️ This is an ALERT range, not a patrol or vision radius.
pub const ALERT_RADIUS_FIXED: f32 = 34.0;

/// The same alert range for `PatrolEnemyNode`.
///
/// **Bytes:** VA `0x697C30` = `00 00 b0 41` = `22.0`. ⚠️ M7.7 read this as "how far a patrolling
/// body looks for its next patrol point" and built the port's patrol on it. It is the alert range.
/// M9 read `thinkPatrol`'s tail and removed the borrowed number: the patrol point is a uniformly
/// random cell of the body's move-point-bounded pass field, and no radius takes part
/// (`crate::logic::ai_turn::AiSide::patrol_step`).
pub const ALERT_RADIUS_PATROL: f32 = 22.0;

/// The flag word `thinkBase`/`thinkAttack`/`thinkPatrol` pass to `sub_5AD870` for an ordinary walk.
///
/// The bits are that function's own decorator switches (recon note `0x5AD870`):
/// `0x200 | 0x100 | 0x80 | 0x20 | 0x4 | 0x2 | 0x1`.
pub const MASK_MOVE: u32 = 0x3A7;

/// The walk toward a REMEMBERED enemy position (`thinkBase`'s state-7 branch):
/// `0x200 | 0x20 | 0x4 | 0x2 | 0x1`.
pub const MASK_MOVE_REMEMBERED: u32 = 0x227;

/// The flag word the PLAYER's own order handlers pass to `sub_5AD870` for a walk.
///
/// **Measured, not guessed** ([ДИЗ], `docs/audit/recon-path-preview.md` §2.5): all 32 call sites of
/// `sub_5AD870` were disassembled and their `flags` argument read off the `push imm` that carries
/// it. `0x8FBB` appears at exactly three of them — `0x568426`, `0x5685EA`, `0x5686D6` — and all
/// three sit in an `ActionManager` slot 1 («create the activity this order asks for»):
/// `GameFormDetail::EntityMoveManager` (`sub_568480`), the shared implementation `sub_5683A0`
/// (`EntityUseManager`/`EntityHackManager`/`TreatmentManager`/`SwapManager`/…), and `sub_568640`.
/// Every AI word (`0x3A7`, `0x227`, `0x27`, `0x47`, `0x42`) lacks [`DRV_PATH_SHOW`].
pub const MASK_MOVE_PLAYER: u32 = 0x8FBB;

/// `sub_5AD870`'s decorator bit for `PathShowDrv` — the class that owns hex overlay layer 0
/// (`path_grid`).
///
/// **The gate is disassembled** ([ДИЗ] `0x5AD99C`: `test bl, 0x10` / `je 0x5AD9D1`, and on the taken
/// side `operator new(0x18)` + `call 0x5C0190` = `PathShowDrv::ctor`). Since `sub_5AD870`
/// unconditionally ends in `sub_5BB5D0` (`MoveActivity::ctor`), this bit is the whole difference
/// between "a walk that lights the grey route" and "a walk that does not" — which is why the port
/// carries it as an argument of its own mover construction rather than assuming an answer.
pub const DRV_PATH_SHOW: u32 = 0x10;

/// ⭐ **KDR-50.** `sub_5AD870`'s decorator bit for `PassDrv` — the driver of walking THROUGH
/// dangerous ground. [ДИЗ] `0x5AD95D`: `test bl, 0x20` / `or eax, 6` — the bit puts `PassDrv`
/// in mode 6, and `PassDrv::ctor` (`sub_5BEF60`) turns mode 6 into bit 4 of its own flag word
/// (`test al, 4`): «разрешение урона опасной зоны». `PassDrv`'s tick (`sub_5BF2B0`) applies
/// its every-5th-step flame damage ONLY while that bit is set.
///
/// Every walking word carries it — [`MASK_MOVE`], [`MASK_MOVE_REMEMBERED`],
/// [`MASK_MOVE_PLAYER`] and [`MASK_MOVE_SCRIPT`] alike — so in this port every ordinary walk
/// permits the zone damage, and only a word WITHOUT the bit would walk fire unharmed. The
/// rotate words (`0x187`, `0x87`) lack it, but they produce no route at all.
pub const DRV_ZONE_DAMAGE: u32 = 0x20;

/// ⭐ **Task D1.** `sub_5AD870`'s decorator bit for `UpdateMPDrv` — the ONE class in the chain that
/// takes movement points off a body.
///
/// **Disassembled, both halves** ([ДИЗ]): the gate is `0x5AD9D1 test bl, 1` / `je 0x5ADA3E`, and on
/// the taken side `operator new(0x14)` + `call 0x5BF9C0`; that constructor writes the two vftables
/// of `UpdateMPDrv` — `0x5BF9DC mov dword ptr [ecx], 0x698074` and
/// `0x5BF9E2 mov dword ptr [ecx+8], 0x698088`, both names straight out of the image's own RTTI.
/// Its visitor then takes the price the factory snapshotted into `+12` off the body: slot 1
/// (`sub_5BFA50`) reads the mover's `+64` (`sub_5164F0`), subtracts and writes back through
/// `sub_518E70`; slot 3 (`sub_5BFA20`) calls `sub_518DF0(sub_516680(mover), -price)`, which is
/// [`crate::logic::movepoints::spend_mp`]'s own clamp-at-zero plus event `0x0A`.
///
/// ⇒ **a move whose mask lacks this bit never spends a point, in combat or out of it.**
pub const DRV_UPDATE_MP: u32 = 0x1;

/// `sub_5AD870`'s decorator bit for `MPLimitDrv` — the query-side limiter that refuses a move the
/// body cannot pay for (reason `7`) and which IS gated on combat mode (`sub_5C3800`).
///
/// [ДИЗ] `0x5ADA73 test bl, 4` / `je 0x5ADAA6` gates `call 0x5BF7C0`, whose constructor writes
/// `0x5BF7D6 mov dword ptr [ecx], 0x69804C` and `0x5BF7DC mov dword ptr [ecx+8], 0x698060` —
/// `MPLimitDrv`'s two vftables.
///
/// ⚠️ **The player's word does NOT carry it and every AI word does** — `0x8FBB & 4 == 0`, while
/// `0x3A7`, `0x227`, `0x47`, `0x27` all have it. The recon note at `sub_5BF8E0` records the sweep
/// that established this, and the split is the reverse of [`DRV_STEP_LIMIT`]'s: the player is
/// limited by the step limiter, the AI by this one, and the script by neither.
pub const DRV_MP_LIMIT: u32 = 0x4;

/// `sub_5AD870`'s decorator bit for `StepLimitDrv` — the limiter that decides whether ANOTHER hex
/// may be entered (reason `6`), and which has **no combat gate at all**.
///
/// [ДИЗ] `0x5ADAA6 test bl, 8` / `je 0x5ADAEF` gates `call 0x5C03A0`, which writes `StepLimitDrv`'s
/// vftables `0x6980F8`/`0x69810C`. It is the class behind BOTH halves of this port's
/// [`crate::logic::movement::MovingBody`] movement-point behaviour: the first-step gate
/// `sub_5BB8B0` asks its slot 2 (`sub_5C03E0` → the move strategy's `sub_581A90` =
/// [`crate::logic::movepoints::hex_budget`]) before the mover ever starts, and `sub_5BBA40` asks it
/// again after every hex entered.
///
/// ⚠️ **Only the PLAYER's word carries it** (`0x8FBB`); every AI word takes [`DRV_MP_LIMIT`]
/// instead, and the script's takes neither.
pub const DRV_STEP_LIMIT: u32 = 0x8;

/// ⭐ **Task D1.** "Is this order limited by movement points at all" — the union of the two
/// limiters, and the flag [`crate::logic::movement::MovingBody::start`] actually takes.
///
/// The two classes are NOT the same: [`DRV_STEP_LIMIT`] refuses with reason `6` and has no combat
/// gate, [`DRV_MP_LIMIT`] refuses with reason `7` and only looks at anything while
/// `sub_5C3800` says combat. **This port collapses them into one `hex_budget` test**, which it has
/// done since M5 and which task D1 did not revisit — the recon that would separate them
/// (`sub_5BF8E0`'s per-route question against `sub_5C03E0`'s per-step one) has not been done, and
/// inventing the difference here would be prohibition 1.
///
/// What D1 DOES establish is the only thing it needs to: **the scripted word carries neither**, so
/// for a scripted walk the collapsed test is simply switched off, and no order that carried one of
/// them before carries fewer now.
pub const DRV_MOVE_POINT_LIMITERS: u32 = DRV_MP_LIMIT | DRV_STEP_LIMIT;

/// ⭐ **KDR-83.** `sub_5AD870`'s two decorator bits for the drivers that INTERRUPT a walk the
/// moment a new hostile enters sight — `0x100` builds `OpponentViewDrv` (ctor `sub_5C0CF0`,
/// `[ДИЗ 0x5AD870: (a3 & 0x100) != 0` → `operator new(0x24)` + `call 0x5C0CF0`]`; subscribed via
/// `sub_5AD6D0` to the TEAM vismap (`sub_52BB60`) for a team-4 walker and to the walker's own
/// marker-keyed one otherwise), `0x200` builds `ReactionDrv` (ctor `sub_5BFA80`,
/// `[ДИЗ 0x5AD870: (a3 & 0x200) != 0` → `operator new(0x34)` + `call 0x5BFA80`]`; subscribed via
/// three `sub_514900` to the walker's entity bus codes 1/5/6 and via `sub_5ACAE0` to its own
/// marker bus). Both answer the chain's slot-2 "may the next hex be entered" question
/// (`sub_5C0F20` / `sub_5BFE10`) with a REFUSAL while their set of newly seen hostiles is
/// non-empty — the same slot `sub_5BBA40` asks after every entered hex, so the check is PER HEX,
/// and the refusal parks the body on the hex it is standing on
/// (`sub_5BB8B0`/`sub_5BBA40` close the activity on a `0`).
///
/// **Every walking word carries both bits EXCEPT the scripted one**: `0x8FBB` (player),
/// `0x3A7` (AI) and `0x227` (remembered position) all have `0x100|0x200`; `0x80020`
/// ([`MASK_MOVE_SCRIPT`]) has neither — a cutscene walk is never interrupted.
pub const DRV_SPOT_INTERRUPT: u32 = 0x100 | 0x200;

/// ⭐ **KDR-83.** `sub_5AD870`'s bit that turns the spotted-enemy MESSAGE on:
/// `[ДИЗ 0x5AD870: (a3 & 0x100) != 0 && (a3 & 0x8000) != 0 → mode 2]` — the mode word handed to
/// `OpponentViewDrv`'s ctor — and the driver's vismap handler posts the message only when that
/// mode carries bit 2 (`[ДИЗ sub_5C0FF0: if ((mode & 2) != 0)]` builds the `"enemy_spotted"`
/// line and calls `sub_56E350`). The string table resolves the key to `"%s: обнаружен враг!!!"`
/// ([ДАН] `Scripts/Logic/str_res.txt`), the `%s` being the WALKER's own name (the driver's
/// `+32`, the entity its ctor stored).
///
/// Of the walking words only the PLAYER's carries it: `0x8FBB & 0x8000 != 0`, every AI word and
/// the scripted word lack the bit — an enemy patrol stops silently, your fighter's walk comes
/// with the message.
pub const DRV_SPOT_MESSAGE: u32 = 0x8000;

/// ⭐ **KDR-147 (волна 4, D19/P4).** `sub_5AD870`'s decorator bit for `DecAccuracyDrv` —
/// the driver that charges the RUN penalty for a completed walk.
///
/// The factory gate is THREE conditions at once (контракт
/// `docs/audit/2026-09-11-recon-contracts.md` §2.1): the moving entity must be a HUMAN,
/// the word must carry THIS bit, and the runner must be in run mode (`GraphHuman+44 == 1`,
/// the port's [`crate::logic::movepoints::Gait::Run`]). The driver itself (`sub_5C05B0`,
/// vtable `0x698130`): slot 2 (`sub_5C0700`) counts the walk's ENTERED HEXES — calls of the
/// chain's slot-2 question, the same seam `sub_5BBA40` bills — and slot 1 (`sub_5C0720`)
/// fires once at activity completion (`a3 == 0`):
/// `d = min(trunc((counter-1) * accuracy_fall_factor), effective_accuracy)`, takes `d` off
/// the live accuracy channel (`sub_518C80`, event `0xF`) and adds the same `d` to the
/// recovery debt `H[68]` (`sub_514120`), then detaches the body reference so a second
/// completion cannot charge twice.
///
/// **Which words carry it:** `0x8FBB` (player) does; `0x3A7`, `0x227` (AI) and `0x80020`
/// (script) do not — «скриптовая ходьба и движения ИИ декоратор НЕ получают (условия
/// фабрики)». A run TAKEN but never completed charges nothing: the penalty is not the
/// button.
pub const DRV_ACCURACY_FALL: u32 = 0x800;

/// `sub_5AD870`'s LAST argument rather than a decorator — `MoveActivity+76`
/// (`sub_5BB5D0`: `*((_BYTE *)this + 76) = a6`, filled with `(mask & 0x80000) != 0`), the "forced
/// mover" flag that picks the entity's slot 7 instead of slot 8.
///
/// Exactly one caller in the image sets it: `PoL::MovePersonAct::start` (`0x633810`). See
/// `crate::level::scene::GameScene::start_move_along`'s own note on why this port reproduces the
/// flag's absence rather than the latch behind it.
pub const DRV_FORCED_MOVER: u32 = 0x8_0000;

/// ⭐ **Task D1.** The flag word `PoL::MovePersonAct::start` (`0x633810`) passes to `sub_5AD870`
/// for `walk`/`run`/`crawl` and their `z` forms — the one caller in the whole image whose word
/// resembles neither the player's nor any AI's.
///
/// `0x80020` = [`DRV_FORCED_MOVER`] plus the `0x20` that puts `PassDrv` in mode `6`
/// ([ДИЗ] `0x5AD95D test bl, 0x20` / `or eax, 6`). It carries **neither [`DRV_UPDATE_MP`], nor
/// [`DRV_MP_LIMIT`], nor [`DRV_STEP_LIMIT`], nor [`DRV_PATH_SHOW`]** — so a scripted walk spends
/// nothing, is never refused for want of points, always walks its whole route, and does not light
/// the player's grey route. `docs/audit/recon-script-04-acts.md` §Q5 carries the call site.
pub const MASK_MOVE_SCRIPT: u32 = DRV_FORCED_MOVER | 0x20;

/// A sweep leg of the look-round: `0x100 | 0x80 | 0x4 | 0x2 | 0x1`.
pub const MASK_ROTATE_SWEEP: u32 = 0x187;

/// The turn onto a target before shooting: `0x80 | 0x4 | 0x2 | 0x1`.
pub const MASK_ROTATE_AIM: u32 = 0x87;

/// ⭐ **KDR-125**: the flag word of the Shift+click turn — `EntityRotateManager` slot 3
/// (`sub_568800`) pushes `0x8187` verbatim into `sub_5ADFC0` ([ДИЗ 0x568831]).
/// `0x187` is the sweep set of decorators ([`MASK_ROTATE_SWEEP`]) plus the `0x8000` bit
/// whose meaning is UNRESOLVED there (the same bit [`MASK_SHOOT_PLAYER`] carries against
/// [`MASK_SHOOT_AI`]); bit `0` is what bills the turn.
pub const MASK_ROTATE_CLICK: u32 = 0x8187;

/// M13 (P1-16): the flag word the AI passes to `sub_5AE2E0` for "shoot at ENTITY id".
///
/// `sub_5B7360` -- the one command `sub_5A80B0`/`sub_5A9000`/`sub_5AB170` issue to attack a body --
/// builds it as `0x17087`, and unlike the move masks this one is `sub_5AE2E0`'s own switch board,
/// not `sub_5AD870`'s: `0x1 | 0x2 | 0x80` are three `Drv` decorators, `0x1000` flips the manager's
/// flag `25` to `59`, `0x2000`/`0x4000` attach the target watcher and the shot notifier, and
/// `0x10000` sets the manager's bit `4`.
pub const MASK_SHOOT_AI: u32 = 0x1_7087;

/// The same word on the PLAYER's path -- `GameFormDetail::EntityShootManager` (`sub_567BC0`) passes
/// `0x1F083`.
///
/// The two differ in exactly two bits (`0x17087 ^ 0x1F083 == 0x8004`): the player's word carries
/// `0x8000` and the AI's carries `0x4`. Neither bit appears in `sub_5AE2E0`'s recovered switch, so
/// what they decorate is UNRESOLVED; both words are recorded verbatim rather than flattened into
/// one, so the difference survives until somebody reads that switch to the end.
pub const MASK_SHOOT_PLAYER: u32 = 0x1_F083;

/// M12 (P1-12): a CIVILIAN turning onto the heading of the route point it just reached --
/// `sub_598A00`'s `sub_5AE170(body, facing, 3)`, `0x2 | 0x1`.
///
/// The narrowest rotate mask in the port, and the difference matters: bit `0` is set, so the turn
/// is BILLED, while the two decorator bits the combat classes add (`0x80`, `0x100`) are not
/// there. A civilian arriving somewhere pays for looking the way its route told it to.
pub const MASK_ROTATE_CIVILIAN: u32 = 0x3;

/// `sub_5B7EC0` -- the angle normalizer every AI angle goes through before it is compared.
///
/// Read in full: `fmod(a, 2*pi)`, plus `2*pi` when the INPUT was negative. So the result lives in
/// `[0, 2*pi)`, which is the same convention [`crate::logic::movement`] already uses.
#[must_use]
pub fn normalize_angle(angle: f32) -> f32 {
    let two_pi = core::f32::consts::TAU;
    let m = angle % two_pi;
    if angle < 0.0 {
        m + two_pi
    } else {
        m
    }
}

/// Is the body turned onto the angle it wants, closely enough to act?
///
/// `thinkAttack` and `thinkLookRound` both ask this the same way, and it is a **plain absolute
/// difference of two normalized angles**, not a shortest-arc one:
///
/// ```text
/// if ( fabs(*((float *)this + 15) - normalize(current_facing)) < dword_7088D0 )
/// ```
///
/// ⚠️ **That is a shipped quirk and it is reproduced deliberately.** Both operands are in
/// `[0, 2*pi)` ([`normalize_angle`], read in full), so a body facing `6.28` that wants `0.01` reads
/// a difference of `6.27` and calls itself NOT aimed, even though the real gap is a fiftieth of a
/// radian. Rather than a spin, the cost is one wasted frame: the turn itself takes the short arc
/// and lands immediately, and the next frame's test passes.
///
/// Reproducing it is the point -- a shortest-arc test here would be the port quietly fixing the
/// engine, and this project's whole method is that it must not.
#[must_use]
pub fn is_turned_onto(current_facing: f32, wanted: f32) -> bool {
    (normalize_angle(wanted) - normalize_angle(current_facing)).abs() < AIM_EPSILON
}

/// `ShootActivity`'s own aim gate — **three degrees, not six, and not the same test.**
///
/// ⭐ **This closes a long-standing UNRESOLVED of the project.** `sub_547630` is not a comparison at
/// all: it is a tail `jmp` into slot 23 (`mov eax,[eax+0x5c]`), and slot 23 is `sub_446EC0`. The
/// project recorded the threshold as "a field nobody could find", and that was a decompiler
/// artefact — Hex-Rays dropped the operand of
///
/// ```text
/// 0x446F6F  movsd xmm0, qword ptr [0x6849e0]   ; the threshold, as a DOUBLE
/// 0x446F7C  call  0x63FFF0                     ; cos
/// 0x446F95  cvtsd2ss xmm0, xmm0
/// 0x446FAD  comiss xmm0, xmm2                  ; cos(threshold) vs the dot product
/// 0x446FB0  seta  al                           ; -> "still needs turning"
/// ```
///
/// `0x6849E0` = `00 00 00 00 ea ce aa 3f` = `0.05235987901687622` = π/60 = **3.000000°**, and it
/// sits in `.rdata` with exactly one reader and no writer anywhere in the image — so this is a
/// literal, not a field, and the rule "never pick a constant for a field whose writer you did not
/// find" does not apply. Both constants above were read out of the PE by this project's coordinator,
/// not taken from the recon report.
///
/// Two differences from [`is_turned_onto`], and both matter:
///
/// * **three degrees, not six.** `thinkAttack`'s own gate (`0x7088D0` = π/30 = 6°) decides whether
///   the AI shoots or queues a rotate; this one decides when the ALREADY QUEUED shot stops swinging
///   the body and brings the weapon up. The port answered the second with the first;
/// * **a dot product, not a difference of angles.** `sub_446EC0` compares `cos(3°)` against the dot
///   of two unit directions, which cannot wrap. [`is_turned_onto`]'s wraparound quirk is real and
///   reproduced on purpose — but it belongs to `thinkAttack`, and importing it here invented a
///   defect the engine does not have.
///
/// `cos(wanted - current)` IS that dot product: both directions are unit, so their dot is the cosine
/// of the angle between them. Written this way rather than as two `Vec2`s because the port carries
/// facings as angles, and building vectors only to dot them back would add rounding the original
/// does not have.
///
/// Returns "aimed", i.e. the NEGATION of what slot 23 returns — the original's caller inverts it at
/// the call site, this port inverts it here, and the port's `ShootFrame::turned_onto_target` has
/// always been phrased positively.
#[must_use]
// The negation is the instruction, not a stylistic accident. `comiss; seta` yields `0` when the
// operands are UNORDERED, so a NaN dot makes slot 23 answer "no more turning needed"; `!(a > b)`
// reproduces exactly that, while `dot >= threshold` would answer the opposite. Same reasoning as
// `crate::logic::options::quantize`'s own `!(x > 0.0)`.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn is_shot_aligned(current_facing: f32, wanted: f32) -> bool {
    // `movsd [0x6849E0]` -> `call cos` -> `cvtsd2ss`: the cosine is taken in DOUBLE and narrowed
    // afterwards, so the threshold is computed the same way here.
    let threshold = SHOT_ALIGN_RADIANS.cos() as f32;
    let dot = (wanted - current_facing).cos();
    // `comiss cos(threshold), dot; seta` answers "still needs turning" when the cosine is GREATER,
    // i.e. when the angle is wider than the threshold. Aimed is the complement.
    !(threshold > dot)
}

/// π/60 = 3 degrees — `0x6849E0`, a `double` in `.rdata`. See [`is_shot_aligned`].
pub const SHOT_ALIGN_RADIANS: f64 = 0.052_359_879_016_876_22;

/// A node's progress phase -- the original's field `+0x0C`.
///
/// ⚠️ Replaces M7.4's two-valued `ai_node::Phase`, which folded these four into `Idle`/`Retry` and
/// whose own doc warned that the name said the opposite of the effect. The values are the
/// original's own, read across `thinkBase`, `thinkAttack` and `thinkPatrol`, and [`Self::Spent`]
/// being `3` is what `sub_5B8160` tests (disassembled in full at `0x5B8160..0x5B81A4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum TurnPhase {
    /// `0` -- nothing claimed yet. `sub_5B8750` writes this when asked without a `done` pointer.
    #[default]
    Clear = 0,
    /// `1` -- the turn has just begun. `thinkAttack` clears the ignore list when it reads this, so
    /// the list lives exactly one turn.
    Started = 1,
    /// `2` -- working: an activity was queued, or a decision was made and the frame given up.
    Working = 2,
    /// `3` -- **the turn is played out.** This is the value `sub_5B8160` turns into a `1.0`
    /// fraction and a `done` flag.
    Spent = 3,
}

impl TurnPhase {
    /// Whether this phase means the node has played its turn out -- `sub_5B8160`'s own test.
    #[must_use]
    pub const fn is_spent(self) -> bool {
        matches!(self, Self::Spent)
    }
}

/// Why a node was interrupted -- the original's field `+0x24`, read by `thinkAttack`'s `switch`.
///
/// The codes are the ones the state bodies subscribe to via `sub_5AD6D0(node+0x20, code)` (recon
/// note `0x5AD6D0`), and `thinkAttack` names each one in the line it prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum Interrupt {
    /// `0` -- nothing pending; `thinkAttack` falls through to its main body.
    #[default]
    None = 0,
    /// `1` -- "нет линии огня - добавляем врага в список игнорирования". The target goes into the
    /// node's ignore list and the decision is retaken. **The only code whose handler re-dispatches
    /// in the same frame.**
    NoLineOfFire = 1,
    /// `4` -- "сработала реакция или увидел нового врага". The ignore list is cleared and the phase
    /// goes back to [`TurnPhase::Started`], i.e. the turn is retaken from the top.
    Reaction = 4,
    /// `5` -- the same printed line as [`Self::Reaction`] and the same handling.
    NewEnemy = 5,
    /// `7` -- "закончились мувпоинты". The phase goes to [`TurnPhase::Spent`].
    OutOfMovePoints = 7,
}

impl Interrupt {
    /// The numeric code, as passed to `sub_5AD6D0` and stored in the node's field.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// The code as the original stores it, or `None` for a value it never uses.
    #[must_use]
    pub const fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::None),
            1 => Some(Self::NoLineOfFire),
            4 => Some(Self::Reaction),
            5 => Some(Self::NewEnemy),
            7 => Some(Self::OutOfMovePoints),
            _ => None,
        }
    }

    /// Whether this interrupt makes the handler run again in the SAME frame rather than giving the
    /// frame up -- true only for [`Self::NoLineOfFire`], which is the single branch of `thinkAttack`
    /// that returns a non-zero value to the dispatcher.
    #[must_use]
    pub const fn re_dispatches(self) -> bool {
        matches!(self, Self::NoLineOfFire)
    }
}

/// Whether a camera focus object is built for an activity -- `CameramanImp`'s slot 3, `sub_52AB50`.
///
/// The body of that function, in full:
///
/// ```text
/// focus = nullptr;
/// if ( (cameraman+4 & 2) != 0                        // ordinary showing is enabled
///      || ( type(entity) == 4 && slot5 != 0
///           && mood_code(entity) != 0 ) )            // ...or the body is under a mood
///     if ( sub_5284D0(cameraman, entity) )           // the hidden-movement matcher
///         focus = new EntityFocus(entity);
/// ```
///
/// `show_enabled` is that flag bit `2`, `mood_nonzero` a panic/shock/berserk code, and
/// `mask_allows` the matcher's answer (this port's `crate::logic::hidden_movement`).
///
/// **A `None` does not cancel the activity.** It only means the constructor will not call the focus
/// object's slot 2 -- the walk, turn or shot plays exactly the same. The port's own inversion of
/// this (fast-forwarding an unwatched move) is what M8 removed.
#[must_use]
pub const fn camera_focus(show_enabled: bool, mood_nonzero: bool, mask_allows: bool) -> bool {
    (show_enabled || mood_nonzero) && mask_allows
}

/// The one virtual method an activity has -- slot 1 of its vtable.
pub trait Activity {
    /// One frame. `true` means "still playing", and the owner keeps it; `false` means finished, and
    /// the owner DROPS it (the original calls the destructor with the delete flag).
    fn tick(&mut self) -> bool;

    /// Which of the ten shipped activity classes this stands in for -- for logs and tests.
    fn kind(&self) -> Kind;
}

/// The shipped activity classes this port models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `MoveActivity`, vtable `0x697E8C`.
    Move,
    /// `RotateActivity`, vtable `0x697F50`.
    Rotate,
    /// `ShootActivity`, vtable `0x697ED4`.
    Shoot,
    /// ⭐ KDR-49: `ThrowActivity` (ctor `sub_5BC4A0`; vtable в tsv-разметке GrenadeThrowManager
    /// `0x697FC8` — это МЕНЕДЖЕР, у самой активности своя).
    Throw,
}

impl Kind {
    /// The engine's own class name.
    #[must_use]
    pub const fn class_name(self) -> &'static str {
        match self {
            Self::Move => "MoveActivity",
            Self::Rotate => "RotateActivity",
            Self::Shoot => "ShootActivity",
            Self::Throw => "ThrowActivity",
        }
    }

    /// The flag word the node passes to `sub_5AD870` when it queues this kind for an ordinary
    /// action -- see the `MASK_*` constants.
    #[must_use]
    pub const fn default_mask(self) -> u32 {
        match self {
            Self::Move => MASK_MOVE,
            Self::Rotate => MASK_ROTATE_SWEEP,
            // M13 (P1-16): NOT `0` any more. `ShootActivity` does not go through `sub_5AD870`'s
            // move-chain builder -- it is built by `sub_5AE2E0`, whose own switch board this word
            // drives -- but it has a mask all the same, and `sub_5B7360`'s is the one the AI uses.
            Self::Shoot => MASK_SHOOT_AI,
            // ⭐ KDR-49: бросок тоже строится своей фабрикой (`sub_5AE600`), не `sub_5AD870` —
            // слово здесь её маска «метательного» (772 = 4|256|512), ради полноты карты.
            Self::Throw => 772,
        }
    }
}

/// The node's activity field, `+0x10`, with `sub_5B8750`'s ownership rules.
#[derive(Default)]
pub struct ActivitySlot {
    current: Option<Box<dyn Activity>>,
}

impl core::fmt::Debug for ActivitySlot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ActivitySlot")
            .field("current", &self.current.as_ref().map(|a| a.kind()))
            .finish()
    }
}

impl ActivitySlot {
    #[must_use]
    pub fn new() -> Self {
        Self { current: None }
    }

    /// Queue an activity, replacing whatever was there.
    ///
    /// Replacing is what the state bodies do: each one builds the new activity, swaps it into the
    /// field and releases the old one (`if ( v9 != v10 && v10 != nullptr ) (**v10)(v10, 1);` in
    /// `thinkBase` and its siblings).
    pub fn queue(&mut self, activity: Box<dyn Activity>) {
        self.current = Some(activity);
    }

    /// Whether an activity is playing right now -- the node's own "previous action busy" test.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.current.is_some()
    }

    /// What is queued, if anything.
    #[must_use]
    pub fn kind(&self) -> Option<Kind> {
        self.current.as_ref().map(|a| a.kind())
    }

    /// One frame of `sub_5B8750`'s first branch.
    ///
    /// Returns whether the FRAME IS SPENT -- which is `true` whenever anything was queued at all,
    /// including the frame the activity finishes on. The original returns `1` from that whole
    /// branch and writes `*done = 0` regardless of what the tick answered, so an activity that ends
    /// this frame still costs the node its frame; the node picks up in the next one.
    pub fn tick(&mut self) -> bool {
        let Some(activity) = self.current.as_mut() else {
            return false;
        };
        if !activity.tick() {
            // Finished: detached and deleted here, exactly where `sub_559A40` + `dtor(1)` run.
            self.current = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// An activity that reports "still playing" a fixed number of times, counting its ticks.
    struct Counted {
        left: u32,
        ticks: Rc<Cell<u32>>,
        kind: Kind,
    }

    impl Activity for Counted {
        fn tick(&mut self) -> bool {
            self.ticks.set(self.ticks.get() + 1);
            if self.left == 0 {
                return false;
            }
            self.left -= 1;
            true
        }

        fn kind(&self) -> Kind {
            self.kind
        }
    }

    fn counted(left: u32, kind: Kind) -> (Box<dyn Activity>, Rc<Cell<u32>>) {
        let ticks = Rc::new(Cell::new(0));
        (
            Box::new(Counted {
                left,
                ticks: Rc::clone(&ticks),
                kind,
            }),
            ticks,
        )
    }

    #[test]
    fn an_empty_slot_does_not_spend_the_frame() {
        let mut slot = ActivitySlot::new();
        assert!(!slot.is_busy());
        assert!(!slot.tick());
        assert_eq!(slot.kind(), None);
    }

    #[test]
    fn a_playing_activity_spends_the_frame_and_is_kept() {
        let mut slot = ActivitySlot::new();
        let (activity, ticks) = counted(2, Kind::Move);
        slot.queue(activity);

        assert!(slot.tick());
        assert_eq!(ticks.get(), 1);
        assert!(slot.is_busy());
        assert_eq!(slot.kind(), Some(Kind::Move));
    }

    #[test]
    fn the_finishing_frame_is_still_spent_and_the_activity_is_dropped() {
        let mut slot = ActivitySlot::new();
        // `left = 0` means the very first tick answers `false`.
        let (activity, ticks) = counted(0, Kind::Rotate);
        slot.queue(activity);

        // The frame IS spent even though the activity ended in it -- `sub_5B8750` returns `1` from
        // the whole branch, not from the tick's answer.
        assert!(slot.tick());
        assert_eq!(ticks.get(), 1);
        assert!(!slot.is_busy());

        // ...and the NEXT frame is free, because the slot is empty now.
        assert!(!slot.tick());
        // Still exactly one tick: a dropped activity is never ticked again.
        assert_eq!(ticks.get(), 1);
    }

    #[test]
    fn queueing_replaces_and_the_old_one_stops_being_ticked() {
        let mut slot = ActivitySlot::new();
        let (first, first_ticks) = counted(10, Kind::Move);
        let (second, second_ticks) = counted(10, Kind::Shoot);
        slot.queue(first);
        slot.tick();
        assert_eq!(first_ticks.get(), 1);

        slot.queue(second);
        slot.tick();
        assert_eq!(second_ticks.get(), 1);
        // The replaced activity was released, not left ticking alongside.
        assert_eq!(first_ticks.get(), 1);
        assert_eq!(slot.kind(), Some(Kind::Shoot));
    }

    #[test]
    fn a_two_frame_activity_is_ticked_exactly_three_times() {
        let mut slot = ActivitySlot::new();
        let (activity, ticks) = counted(2, Kind::Move);
        slot.queue(activity);

        // Two frames answering "still playing", then one answering "finished".
        assert!(slot.tick());
        assert!(slot.tick());
        assert!(slot.tick());
        assert_eq!(ticks.get(), 3);
        assert!(!slot.is_busy());
    }

    #[test]
    fn the_camera_never_gates_the_activity_only_the_focus() {
        // Ordinary showing enabled and the matcher agrees -- a focus is built.
        assert!(camera_focus(true, false, true));
        // The matcher refuses: NO focus...
        assert!(!camera_focus(true, false, false));
        // ...and it refuses a moody body just the same -- the matcher is the outer gate.
        assert!(!camera_focus(false, true, false));
        // Showing disabled, but the body is under a mood: `sub_52AB50`'s second disjunct.
        assert!(camera_focus(false, true, true));
        // Neither: no focus even though the matcher would allow it.
        assert!(!camera_focus(false, false, true));
    }

    #[test]
    fn interrupt_codes_are_the_originals() {
        assert_eq!(Interrupt::None.code(), 0);
        assert_eq!(Interrupt::NoLineOfFire.code(), 1);
        assert_eq!(Interrupt::Reaction.code(), 4);
        assert_eq!(Interrupt::NewEnemy.code(), 5);
        assert_eq!(Interrupt::OutOfMovePoints.code(), 7);

        // The codes the original never writes have no meaning here -- both sides of the gap.
        assert_eq!(Interrupt::from_code(2), None);
        assert_eq!(Interrupt::from_code(3), None);
        assert_eq!(Interrupt::from_code(6), None);
        assert_eq!(Interrupt::from_code(8), None);
        assert_eq!(Interrupt::from_code(1), Some(Interrupt::NoLineOfFire));
        assert_eq!(Interrupt::from_code(7), Some(Interrupt::OutOfMovePoints));
    }

    #[test]
    fn only_no_line_of_fire_re_dispatches() {
        assert!(Interrupt::NoLineOfFire.re_dispatches());
        assert!(!Interrupt::None.re_dispatches());
        assert!(!Interrupt::Reaction.re_dispatches());
        assert!(!Interrupt::NewEnemy.re_dispatches());
        assert!(!Interrupt::OutOfMovePoints.re_dispatches());
    }

    #[test]
    fn only_phase_three_is_spent() {
        assert_eq!(TurnPhase::Clear as i32, 0);
        assert_eq!(TurnPhase::Started as i32, 1);
        assert_eq!(TurnPhase::Working as i32, 2);
        assert_eq!(TurnPhase::Spent as i32, 3);

        assert!(TurnPhase::Spent.is_spent());
        // Both neighbours of the boundary, so a mutant moving the test to `>= 2` or `>= 4` dies.
        assert!(!TurnPhase::Working.is_spent());
        assert!(!TurnPhase::Started.is_spent());
        assert!(!TurnPhase::Clear.is_spent());
        assert_eq!(TurnPhase::default(), TurnPhase::Clear);
    }

    #[test]
    fn the_constants_are_the_bytes_read_out_of_the_image() {
        // VA 0x7088D0 = 50 77 d6 3d
        assert_eq!(AIM_EPSILON.to_bits(), 0x3DD6_7750);
        // VA 0x69609C = 92 0a 06 40
        assert_eq!(SWEEP_FIRST_LEG.to_bits(), 0x4006_0A92);
        // VA 0x697C20 = 00 00 08 42
        assert_eq!(ALERT_RADIUS_FIXED.to_bits(), 0x4208_0000);
        // VA 0x697C30 = 00 00 b0 41
        assert_eq!(ALERT_RADIUS_PATROL.to_bits(), 0x41B0_0000);

        // ...and they are the angles they claim to be.
        assert!((AIM_EPSILON - core::f32::consts::PI / 30.0).abs() < 1e-7);
        assert!((SWEEP_FIRST_LEG - 2.0 * core::f32::consts::PI / 3.0).abs() < 1e-6);
        assert!((SWEEP_SECOND_LEG - 4.0 * core::f32::consts::PI / 3.0).abs() < 1e-6);
    }

    #[test]
    fn the_normalizer_matches_sub_5b7ec0() {
        // Positive stays put.
        assert_eq!(normalize_angle(0.0), 0.0);
        assert!((normalize_angle(1.0) - 1.0).abs() < 1e-6);
        // Above a full turn wraps down.
        let two_pi = core::f32::consts::TAU;
        assert!((normalize_angle(two_pi + 0.5) - 0.5).abs() < 1e-5);
        // Negative gets ONE `+2*pi`, decided by the sign of the INPUT -- so the range is [0, 2pi).
        assert!((normalize_angle(-0.5) - (two_pi - 0.5)).abs() < 1e-5);
        assert!(normalize_angle(-0.5) > 0.0);
    }

    #[test]
    fn the_aim_test_is_an_absolute_difference_and_keeps_the_shipped_quirk() {
        // Dead on, and just inside the 6-degree window on both sides.
        assert!(is_turned_onto(1.0, 1.0));
        assert!(is_turned_onto(1.0, 1.0 + AIM_EPSILON * 0.99));
        assert!(is_turned_onto(1.0, 1.0 - AIM_EPSILON * 0.99));
        // Both sides of the boundary itself: the comparison is strict `<`.
        assert!(!is_turned_onto(1.0, 1.0 + AIM_EPSILON));
        assert!(!is_turned_onto(1.0, 1.0 + AIM_EPSILON * 1.01));

        // THE QUIRK: a hundredth of a radian apart, but on opposite sides of zero. The real gap is
        // 0.02; the engine reads 6.26 and says "not aimed".
        let two_pi = core::f32::consts::TAU;
        assert!(!is_turned_onto(two_pi - 0.01, 0.01));
        // A shortest-arc implementation would answer `true` here -- naming the rejected reading so
        // a "fix" fails this test rather than passing it silently.
        let shortest = {
            let d = (0.01_f32 - (two_pi - 0.01)).rem_euclid(two_pi);
            d.min(two_pi - d)
        };
        assert!(shortest < AIM_EPSILON);
    }

    /// ⭐ The shot gate is a DIFFERENT test from the AI gate, and confusing the two is what this
    /// pins: three degrees rather than six, and a dot product rather than a difference of angles.
    #[test]
    fn the_shot_gate_is_three_degrees_and_cannot_wrap() {
        let three_degrees = (3.0_f32).to_radians();
        assert!(
            (SHOT_ALIGN_RADIANS as f32 - three_degrees).abs() < 1e-7,
            "0x6849E0 is pi/60 exactly: {SHOT_ALIGN_RADIANS}"
        );
        // Half the AI's window: what the six-degree gate accepts, this one must refuse.
        assert!(is_turned_onto(1.0, 1.0 + AIM_EPSILON * 0.9));
        assert!(
            !is_shot_aligned(1.0, 1.0 + AIM_EPSILON * 0.9),
            "5.4 degrees is aimed enough to SHOOT AT but not to FIRE"
        );

        // Inside and outside the three-degree window, both signs.
        assert!(is_shot_aligned(1.0, 1.0));
        assert!(is_shot_aligned(1.0, 1.0 + three_degrees * 0.9));
        assert!(is_shot_aligned(1.0, 1.0 - three_degrees * 0.9));
        assert!(!is_shot_aligned(1.0, 1.0 + three_degrees * 1.1));
        assert!(!is_shot_aligned(1.0, 1.0 - three_degrees * 1.1));

        // ⛔ NO wraparound quirk here -- a dot product cannot have one. The pair that
        // `is_turned_onto` calls "not aimed" (its own reproduced shipped bug) is aimed for the shot
        // gate, because `sub_446EC0` compares cosines of directions rather than angles.
        let two_pi = core::f32::consts::TAU;
        assert!(!is_turned_onto(two_pi - 0.01, 0.01));
        assert!(
            is_shot_aligned(two_pi - 0.01, 0.01),
            "0.02 rad apart is well inside 3 degrees; only an angle-difference test would miss it"
        );
    }

    #[test]
    fn the_masks_decompose_into_sub_5ad870s_own_bits() {
        assert_eq!(MASK_MOVE, 0x200 | 0x100 | 0x80 | 0x20 | 0x4 | 0x2 | 0x1);
        assert_eq!(MASK_MOVE_REMEMBERED, 0x200 | 0x20 | 0x4 | 0x2 | 0x1);
        assert_eq!(MASK_ROTATE_SWEEP, 0x100 | 0x80 | 0x4 | 0x2 | 0x1);
        assert_eq!(MASK_ROTATE_AIM, 0x80 | 0x4 | 0x2 | 0x1);

        // The aim turn is the sweep turn MINUS the 0x100 decorator: the two differ by exactly that
        // bit, which is what makes them different activities rather than a copy-paste.
        assert_eq!(MASK_ROTATE_SWEEP & !0x100, MASK_ROTATE_AIM);
        // The remembered-position walk drops 0x100 and 0x80 from the ordinary one.
        assert_eq!(MASK_MOVE & !(0x100 | 0x80), MASK_MOVE_REMEMBERED);
    }

    /// ⭐ D1: the scripted walk is the ONE order in the game that pays nothing.
    ///
    /// Everything asserted here is a bit read off `sub_5AD870` with a disassembler (each constant's
    /// own doc carries the instruction). The point of writing it down as a test rather than as
    /// prose is that a later pass which "tidies" one of the masks has to face the difference
    /// deliberately.
    #[test]
    fn only_the_scripted_walk_carries_no_movement_point_decorator() {
        // The literal, not the expression the constant is spelled with -- otherwise this line
        // would assert nothing at all.
        assert_eq!(MASK_MOVE_SCRIPT, 0x8_0020);
        for (name, mask) in [
            ("script", MASK_MOVE_SCRIPT),
            ("player", MASK_MOVE_PLAYER),
            ("ai", MASK_MOVE),
            ("ai-remembered", MASK_MOVE_REMEMBERED),
        ] {
            let scripted = name == "script";
            assert_eq!(
                mask & DRV_UPDATE_MP != 0,
                !scripted,
                "{name}: only the scripted order lacks the class that SPENDS points"
            );
            assert_eq!(
                mask & DRV_MOVE_POINT_LIMITERS != 0,
                !scripted,
                "{name}: only the scripted order lacks BOTH limiters"
            );
        }
        // ...and which limiter it is splits player from AI, the reverse way round each time.
        assert_eq!(MASK_MOVE_PLAYER & DRV_MOVE_POINT_LIMITERS, DRV_STEP_LIMIT);
        assert_eq!(MASK_MOVE & DRV_MOVE_POINT_LIMITERS, DRV_MP_LIMIT);
        assert_eq!(MASK_MOVE_REMEMBERED & DRV_MOVE_POINT_LIMITERS, DRV_MP_LIMIT);
        // The forced mover is in exactly one word of the whole image.
        assert_eq!(MASK_MOVE_SCRIPT & DRV_FORCED_MOVER, DRV_FORCED_MOVER);
        assert_eq!(MASK_MOVE_PLAYER & DRV_FORCED_MOVER, 0);
        assert_eq!(MASK_MOVE & DRV_FORCED_MOVER, 0);
        // ⭐ KDR-83: both interrupt drivers ride every walking word EXCEPT the scripted one, and
        // the spotted-enemy message is the PLAYER's bit alone ([ДИЗ 0x5AD870, слова из
        // docs/audit/recon-path-preview.md §2.5]).
        assert_eq!(MASK_MOVE_PLAYER & DRV_SPOT_INTERRUPT, DRV_SPOT_INTERRUPT);
        assert_eq!(MASK_MOVE & DRV_SPOT_INTERRUPT, DRV_SPOT_INTERRUPT);
        // The remembered-position word carries ReactionDrv only (`0x227` has no `0x100`) -- the
        // walk stays interruptible through the other driver, which is why the port asks the OR.
        assert_eq!(MASK_MOVE_REMEMBERED & DRV_SPOT_INTERRUPT, 0x200);
        assert_eq!(MASK_MOVE_SCRIPT & DRV_SPOT_INTERRUPT, 0);
        assert_ne!(MASK_MOVE_PLAYER & DRV_SPOT_MESSAGE, 0);
        assert_eq!(MASK_MOVE & DRV_SPOT_MESSAGE, 0);
        assert_eq!(MASK_MOVE_SCRIPT & DRV_SPOT_MESSAGE, 0);
        // ⭐ KDR-147/D19: the run-accuracy decorator rides the PLAYER's word alone — AI
        // and scripted walks never charge the run penalty, whatever their gait
        // (контракт §2.1: «условия фабрики»).
        assert_eq!(MASK_MOVE_PLAYER & DRV_ACCURACY_FALL, DRV_ACCURACY_FALL);
        assert_eq!(MASK_MOVE & DRV_ACCURACY_FALL, 0);
        assert_eq!(MASK_MOVE_REMEMBERED & DRV_ACCURACY_FALL, 0);
        assert_eq!(MASK_MOVE_SCRIPT & DRV_ACCURACY_FALL, 0);
    }

    #[test]
    fn kinds_carry_the_engines_own_names_and_masks() {
        assert_eq!(Kind::Move.class_name(), "MoveActivity");
        assert_eq!(Kind::Rotate.class_name(), "RotateActivity");
        assert_eq!(Kind::Shoot.class_name(), "ShootActivity");

        assert_eq!(Kind::Move.default_mask(), MASK_MOVE);
        assert_eq!(Kind::Rotate.default_mask(), MASK_ROTATE_SWEEP);
        // M13 (P1-16): the AI's own shot word, `sub_5B7360`'s `0x17087`.
        assert_eq!(Kind::Shoot.default_mask(), MASK_SHOOT_AI);
        assert_eq!(MASK_SHOOT_AI, 0x1_7087);
        assert_eq!(MASK_SHOOT_PLAYER, 0x1_F083);
        // The two shot paths differ in exactly two bits -- see `MASK_SHOOT_PLAYER`'s own doc.
        assert_eq!(MASK_SHOOT_AI ^ MASK_SHOOT_PLAYER, 0x8004);
    }
}
