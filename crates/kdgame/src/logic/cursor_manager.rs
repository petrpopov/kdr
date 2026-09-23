//! M8 block 5: **which of the original's thirteen cursor managers owns the mouse this frame** —
//! `UsualCursorSelector::select` (`sub_56ED30`) and the two halves of its visitor
//! (`sub_573360` for a selected human, `sub_573620` for a selected vehicle), plus the thing that
//! made six of the thirteen unreachable until now: `UsualCursorAdviser`, which is **five keyboard
//! modifiers**, not a heuristic.
//!
//! Recon: `docs/audit/m8/recon-cursor-managers.md`. Everything below was re-read off the image
//! with `tools/pe_disasm.py` before being written (`0x56ED30`, `0x573360`, `0x573620`, and all six
//! adviser predicates) — the report's Hex-Rays agreed with the instructions on every branch, and
//! the two places it did NOT are called out in the doc comments that follow.
//!
//! # The chain, in the original's own order
//!
//! ```text
//! sub_56ED30 (UsualCursorSelector::select)
//!   device->widget(nullptr)          -> 2  Menu       ; the cursor is over the UI
//!   GameForm+0x30 == nullptr         -> 5  Select     ; nobody is selected
//!   adviser->rotate()   [Shift]      -> 6  Rotate
//!   selected->accept(visitor)                          ; result starts at 0 = Null
//!
//! sub_573360 (the selected unit is a HUMAN)
//!   sub_515EE0(info)                 -> 8  Landing    ; ...seated in a vehicle,
//!                                    -> 5  Select     ;    unless the cursor is on our own side
//!   adviser->attack()   [Ctrl]       -> 10 Treatment  ; ...with a class-32 item in hand,
//!                                    -> 7  Attack     ;    otherwise
//!   adviser->swap()     [G]          -> 11 Swap
//!   adviser->use_()     [Alt]        -> 1  Use
//!   adviser->hack()     [H]          -> 3  Hack
//!   the entity under the cursor      -> 0/7/5/9/1     ; see `visit_human`
//!   no entity, a hex                 -> 4  Move
//!   no entity, a named object        -> 4 Move or 1 Use, by `sub_5239C0`
//!
//! sub_573620 (the selected unit is a VEHICLE) -- much shorter, and NEVER offers
//!   Use, Hack, Landing or Shipment.
//! ```
//!
//! # ⚠️ Two corrections to what this port used to believe
//!
//! 1. **The hack mode is NOT tested before the chain.** An M8-block-8 revision of this module
//!    routed the sticky `GameForm+40` bit 2 straight to [`CursorManager::Hack`] ahead of
//!    everything, on the theory that the chain could never produce it. Disassembling
//!    `sub_56DA30` settles it: the bit is one of the two things the ADVISER's `hack()` predicate
//!    ORs together (`byte_70DCAB`, i.e. `H` held, or the sticky bit plus "somebody is selected and
//!    can act"), and the adviser is consulted at step **five of the human visitor** — after the UI,
//!    after "nobody selected", after Shift, after being seated in a vehicle, and after Ctrl and G.
//!    Modelling it as an override made `Hack` beat `Menu` and beat "nothing is selected", which the
//!    original never does. It is now exactly [`Modifiers::hack`].
//! 2. **`CursorTarget::Nothing -> Null` was an invention** for the human visitor, and stays true
//!    only for the vehicle one. With no entity and no hex the original asks for the object's NAME
//!    and answers `Move` or `Use` (`sub_5239C0`); `Null` is what is left when there is no name
//!    either. [`CursorTarget::Named`] is that branch.
//!
//! # What still cannot be reached from live port data
//!
//! * [`TargetSide::Enemy`] — no team-string→side table has been recovered
//!   ([`crate::logic::squad::side_of`]); every non-player team reads as `Other`. The hostile
//!   branch does NOT need it: its predicate is the pair relation the recon cites at
//!   [`EntityTarget::hostile`], which the one call site answers from the port's own
//!   `alignment.txt` reproduction ([`crate::level::scene`]'s `hostile_between`, ⭐ KDR-130) —
//!   so hovering a hostile gives the Attack cursor exactly as the original does, without Ctrl.
//! * [`EntityTarget::carrier`] — `e->vtable[7]` ("who is riding / what is inside"), the branch that
//!   produces [`CursorManager::Shipment`]. This port models no vehicle occupancy, so callers pass
//!   `None` and `Shipment` is reachable from tests only.
//! * [`CursorManager::Debug`] — index 12 exists in the manager array and **nothing in
//!   `sub_573360`/`sub_573620` ever writes `12`**. It is in [`CursorManager::ALL`] for the array's
//!   sake and is deliberately unreachable from [`select_manager`].

use super::cursors::CursorKind;

/// The original's thirteen cursor managers, in the order `GameFormImp`'s constructor
/// (`sub_55E890`) puts them into the array at `this+24` — which is the order
/// `UsualCursorSelector::select` returns indices in.
///
/// The criterion for membership is one thing and one thing only: the class derives from
/// `CursorManager` (vtable `0x6937A0`, three slots). `EntityHackManager`, `UsualCursorSelector`,
/// `UsualCursorAdviser`, `CursorDeviceImp` and `QuickSlotSelector` are NOT members — they have
/// other bases, and the task brief that listed them was wrong (recon §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum CursorManager {
    /// `0` `GameFormDetail::NullCursorMgr`, vtable `0x693E88`. Its `test` is `sub_561140` —
    /// `xor al, al; ret`, i.e. **always false**, so the frame ends with no active manager at all
    /// and the snapshot keeps its constructor's [`CursorKind::Normal`]. Its click is `nullsub_1`.
    /// This is what hovering the selected body itself resolves to.
    Null = 0,
    /// `1` `UseCursorMgr`, vtable `0x693EA8`. `test` `sub_5663A0`, click `sub_569380`
    /// (fills the `EntityUseManager` singleton).
    Use = 1,
    /// `2` `MenuCursorMgr`, vtable `0x693E98`. `test` `sub_5633C0`; the click does nothing —
    /// the widget under the cursor handles it.
    Menu = 2,
    /// `3` `HackCursorMgr`, vtable `0x694160`. `test` `sub_562040` ([`crate::logic::hack::test`]),
    /// click `sub_568FB0`.
    Hack = 3,
    /// `4` `MoveCursorMgr`, vtable `0x693EF8`. `test` `sub_563700` (which also prices the route),
    /// click `sub_569110`.
    Move = 4,
    /// `5` `SelectCursorMgr`, vtable `0x693F40`. `test` `sub_5643A0` (own team only), click
    /// `sub_5692D0` → `sub_56B0E0(target, 1)`.
    Select = 5,
    /// `6` `RotateCursorMgr`, vtable `0x693F50`. `test` `sub_563D70`, click `sub_5691D0`.
    /// Reached ONLY by holding Shift.
    Rotate = 6,
    /// `7` `AttackCursorMgr`, vtable `0x69411C`. `test` `sub_561730`, click `sub_568EB0`.
    Attack = 7,
    /// `8` `LandingCursorMgr`, vtable `0x693F80`. `test` `sub_562B30`, click `sub_569020` —
    /// "get out of the vehicle here".
    Landing = 8,
    /// `9` `ShipmentCursorMgr`, vtable `0x693FBC`. `test` `sub_564520`, click `sub_5692F0`.
    Shipment = 9,
    /// `10` `TreatmentCursorMgr`, vtable `0x693FE4`. `test` `sub_5658F0`, click `sub_569350`.
    Treatment = 10,
    /// `11` `SwapCursorMgr`, vtable `0x69403C`. `test` `sub_564D90`, click `sub_569320`.
    Swap = 11,
    /// `12` `DebugCursorMgr`, vtable `0x69405C`. `test` `sub_561A90`, click `nullsub_1`.
    /// The selector never returns this index — see the module doc.
    Debug = 12,
}

impl CursorManager {
    /// The array `sub_55E890` builds, in its own order.
    pub const ALL: [CursorManager; 13] = [
        CursorManager::Null,
        CursorManager::Use,
        CursorManager::Menu,
        CursorManager::Hack,
        CursorManager::Move,
        CursorManager::Select,
        CursorManager::Rotate,
        CursorManager::Attack,
        CursorManager::Landing,
        CursorManager::Shipment,
        CursorManager::Treatment,
        CursorManager::Swap,
        CursorManager::Debug,
    ];

    /// The index `sub_56ED30` returns for this manager — `mov ecx, [esi + eax*4 + 0x18]`.
    #[must_use]
    pub fn index(self) -> u8 {
        self as u8
    }

    /// Inverse of [`Self::index`]; `None` past the array's own thirteen elements.
    #[must_use]
    pub fn from_index(index: u8) -> Option<Self> {
        Self::ALL.get(index as usize).copied()
    }

    /// The [`CursorKind`] this manager's `test` writes into the frame snapshot when it ACCEPTS.
    ///
    /// Slot 2 does double duty (recon §4): the same call both answers "may I act here" and paints
    /// the picture and the four hint lines. `None` means the recon did not read a definite writer,
    /// and the caller must leave the snapshot's own default ([`CursorKind::Normal`]) alone rather
    /// than invent one.
    #[must_use]
    pub fn accepted_kind(self) -> Option<CursorKind> {
        match self {
            // `sub_561140` returns false unconditionally: there is no "accepted" state.
            CursorManager::Null => None,
            // `sub_561280` / `sub_566C20` / `sub_567540`.
            CursorManager::Use => Some(CursorKind::CanUse),
            // `sub_5633C0` writes either `1` or `10` depending on the widget; unread.
            CursorManager::Menu => None,
            // `sub_562040` writes `6` = `CT_SPECIAL` (`PLAN.md` F3,
            // `docs/audit/recon-cursor-managers.md`). ⚠️ There is no separate hack picture in the
            // shipped data: `Cursors.txt` gives `CT_SPECIAL` and `CT_PICKUP` the SAME image,
            // `pickupcursor`. The port showing a pickup hand while hacking is therefore faithful.
            CursorManager::Hack => Some(CursorKind::Special),
            // `sub_563700`, and `sub_563D70` writes the same one.
            CursorManager::Move | CursorManager::Rotate => Some(CursorKind::CanMove),
            // `sub_5643A0`.
            CursorManager::Select => Some(CursorKind::Select),
            // `sub_56F360`, the "can attack" half `sub_561730` calls.
            CursorManager::Attack => Some(CursorKind::CanAttack),
            // `sub_562B30`.
            CursorManager::Landing => Some(CursorKind::Unload),
            // `sub_564520`.
            CursorManager::Shipment => Some(CursorKind::Shipment),
            // `sub_5658F0`.
            CursorManager::Treatment => Some(CursorKind::Pickup),
            // `sub_564D90`. An earlier note here said "nothing writes `CT_SWAP`"; the writer was
            // found (`PLAN.md` F3b).
            CursorManager::Swap => Some(CursorKind::Swap),
            CursorManager::Debug => None,
        }
    }

    /// What this manager's `test` (slot 2) actually leaves in the frame snapshot for a given target
    /// — `None` meaning **it wrote nothing at all**, so the snapshot keeps its constructor default
    /// of [`CursorKind::Normal`] (`0x55F5C3`).
    ///
    /// `PLAN.md` F2. That third state is the whole answer to "why does a level open showing the
    /// SELECT cursor when nobody is selected": with no selection `sub_56ED30` really does hand the
    /// frame to `SelectCursorMgr`, but its `test` (`sub_5643A0`) bails on
    /// `no entity || sub_516670(entity) != 4` **without writing a kind**. The port used
    /// [`Self::accepted_kind`] unconditionally and so painted `selectcursor.tga` over empty ground.
    ///
    /// Only the silent refusers are modelled here. The other ten managers write
    /// [`Self::refused_kind`] when they say no, which this port still does not distinguish — see
    /// `oracle/KNOWN_DIVERGENCES.md`.
    #[must_use]
    pub fn written_kind(self, target: CursorTarget) -> Option<CursorKind> {
        match self {
            // `sub_5643A0`: a kind is written only over a body of the player's own side.
            CursorManager::Select => matches!(
                target,
                CursorTarget::Entity(EntityTarget {
                    side: TargetSide::Player,
                    ..
                })
            )
            .then_some(CursorKind::Select),
            // `sub_561140` returns false unconditionally; `sub_5633C0`'s writer is unread. Both
            // already answer `None` above, and both are silent refusers, so this agrees.
            _ => self.accepted_kind(),
        }
    }

    /// ⭐ **Пишет ли `test` этого менеджера ПЕРВОЙ строкой подсказки имя цели.**
    ///
    /// Замер владельца 2026-08-20: «имя рисуется для любого персонажа, с которым можно хоть
    /// как-то повзаимодействовать». Так и есть — перебор `sub_52B5B0` (отображаемое имя,
    /// `entity+16`) по телам всех тринадцати `test` даёт ровно семь:
    ///
    /// | менеджер | `test`, пишущий имя |
    /// |---|---|
    /// | [`CursorManager::Select`] | `sub_5643A0` |
    /// | [`CursorManager::Use`] | `sub_566C20` — ветка «под курсором сущность» из `sub_5663A0` |
    /// | [`CursorManager::Attack`] | `sub_56F360` — принимающий хвост `sub_561730` |
    /// | [`CursorManager::Hack`] | `sub_562040` |
    /// | [`CursorManager::Treatment`] | `sub_5658F0` |
    /// | [`CursorManager::Swap`] | `sub_564D90` |
    /// | [`CursorManager::Shipment`] | `sub_564520` |
    ///
    /// Остальные шесть (`Null`, `Menu`, `Move`, `Rotate`, `Landing`, `Debug`) не зовут `sub_52B5B0`
    /// вовсе. Разбор — `docs/audit/recon-voice-on-weapon-and-highlight.md` §2.3.
    #[must_use]
    pub fn writes_target_name(self) -> bool {
        matches!(
            self,
            CursorManager::Select
                | CursorManager::Use
                | CursorManager::Attack
                | CursorManager::Hack
                | CursorManager::Treatment
                | CursorManager::Swap
                | CursorManager::Shipment
        )
    }

    /// The [`CursorKind`] this manager's `test` writes when it REFUSES.
    ///
    /// [`CursorKind::CannotMove`] is the engine's universal "no" — the recon counted **39** call
    /// sites writing it. The one manager with its own refusal picture is `Attack`, whose `test`
    /// (`sub_561730`) writes [`CursorKind::CannotAttack`].
    #[must_use]
    pub fn refused_kind(self) -> CursorKind {
        match self {
            CursorManager::Attack => CursorKind::CannotAttack,
            _ => CursorKind::CannotMove,
        }
    }
}

/// ⭐ `UsualCursorAdviser` (vtable `0x6941B4`) — **the keyboard modifiers**, and the single reason
/// this port could not produce seven of the thirteen managers.
///
/// Each predicate is `held(key) || sticky(bit)`. The held half reads
/// `byte_70DC88[DIK]` — the DirectInput "key is down" array, whose base is proved twice over
/// (recon §3.3): left/right pairs differ by exactly `0x80` the way DIK codes do, and
/// `sub_46BCE0` reads `byte_70DCC1` = `DIK_SPACE` and `byte_70DC89` = `DIK_ESCAPE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    /// Slot 1, `sub_56DCE0`: `byte_70DCC0` (`DIK_LMENU 0x38`) or `byte_70DD40` (`DIK_RMENU 0xB8`),
    /// or sticky bit `1`. → [`CursorManager::Use`]. Shipped tip: «Использовать (заж. Alt)».
    pub use_: bool,
    /// Slot 2, `sub_56DA30`: `byte_70DCAB` (`DIK_H 0x23`) or sticky bit `4`.
    /// → [`CursorManager::Hack`]. Shipped tip: «Взломать (Заж. H)».
    pub hack: bool,
    /// Slot 3, `sub_56D9D0`: `byte_70DCA5` (`DIK_LCONTROL 0x1D`) or `byte_70DD25`
    /// (`DIK_RCONTROL 0x9D`), or sticky bit `8`. → [`CursorManager::Attack`], or
    /// [`CursorManager::Treatment`] with a class-32 item in hand. Shipped tip:
    /// «Оружие в руках (Заж. Ctrl)».
    pub attack: bool,
    /// Slot 4, `sub_56DCB0`: `byte_70DCB2` (`DIK_LSHIFT 0x2A`) or `byte_70DCBE`
    /// (`DIK_RSHIFT 0x36`). **No sticky alternative** — the disassembly has no `GameForm` read at
    /// all in this one. → [`CursorManager::Rotate`].
    pub rotate: bool,
    /// Slot 5, `sub_56DCD0`: `byte_70DCAA` (`DIK_G 0x22`), and nothing else — three instructions,
    /// `xor eax, eax; cmp byte ptr [0x70DCAA], al; setne al`. → [`CursorManager::Swap`].
    pub swap: bool,
}

/// Which of the modifier keys are physically HELD this frame — the `byte_70DC88[DIK]` half of
/// each adviser predicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeldKeys {
    /// `DIK_LMENU 0x38` / `DIK_RMENU 0xB8`.
    pub alt: bool,
    /// Cmd on macOS, the Windows key elsewhere. **No counterpart in the original**: the engine
    /// reads Alt and only Alt (`sub_56DCE0`). The port adds it as a second physical source of
    /// `use_` for the macOS build, where the owner's own Wine runs of the original translate
    /// Cmd into `VK_MENU` — so the muscle memory «Cmd+клик = использовать», learned on the
    /// original under Wine, keeps working in the native port (lifts, doors, containers).
    pub logo: bool,
    /// `DIK_LCONTROL 0x1D` / `DIK_RCONTROL 0x9D`.
    pub ctrl: bool,
    /// `DIK_LSHIFT 0x2A` / `DIK_RSHIFT 0x36`.
    pub shift: bool,
    /// `DIK_H 0x23`.
    pub hack: bool,
    /// `DIK_G 0x22`.
    pub swap: bool,
}

/// The sticky half of the same predicates: the HUD's own mode buttons, `GameForm+0x28`.
///
/// `sub_56DCE0`/`sub_56DA30`/`sub_56D9D0` all share one shape (disassembled at `0x56DCF2`,
/// `0x56DA39`, `0x56D9E2`):
///
/// ```text
/// gf = sub_54F530(sub_54F5D0());
/// ecx = gf[0x30];                 ; the selected entity
/// if (ecx && (gf[0x28] & BIT) && ecx->vtable[5]()) return true;
/// ```
///
/// so a mode button only counts while somebody is selected AND that somebody can act at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StickyModes {
    /// `GameForm+0x28`, the bit field the HUD buttons toggle.
    pub bits: u8,
    /// `GameForm+0x30 != nullptr && selected->vtable[5]() != 0`.
    pub selected_can_act: bool,
}

/// `test byte ptr [eax + 0x28], 1` at `0x56DD05` — the "use" mode button.
pub const STICKY_USE: u8 = 1;
/// `test byte ptr [eax + 0x28], 4` at `0x56DA4C` — the "hack" mode button, the one `sub_56B700`
/// XORs off the `H` key.
pub const STICKY_HACK: u8 = 4;
/// `test byte ptr [eax + 0x28], 8` at `0x56D9F5` — the "weapon in hands" mode button.
pub const STICKY_ATTACK: u8 = 8;

/// The five adviser predicates, evaluated together — `sub_56DCE0`, `sub_56DA30`, `sub_56D9D0`,
/// `sub_56DCB0`, `sub_56DCD0`.
///
/// ⚠️ There is a **sixth** slot, `sub_56DA10` (`DIK_T 0x14` held **and** `DIK_LCONTROL`), which
/// `sub_56ED30` never calls. It is deliberately absent here rather than guessed at (recon
/// UNRESOLVED §11.4).
#[must_use]
pub fn adviser(held: HeldKeys, sticky: StickyModes) -> Modifiers {
    let sticky_bit = |bit: u8| sticky.selected_can_act && sticky.bits & bit != 0;
    Modifiers {
        // `held.logo` is the port's macOS addition — Cmd+клик behaves like the owner's Wine runs
        // of the original, whose mac driver delivers Cmd as VK_MENU. See `HeldKeys::logo`.
        use_: held.alt || held.logo || sticky_bit(STICKY_USE),
        hack: held.hack || sticky_bit(STICKY_HACK),
        attack: held.ctrl || sticky_bit(STICKY_ATTACK),
        // No `GameForm` read at all in `sub_56DCB0`/`sub_56DCD0`: these two are the key or nothing.
        rotate: held.shift,
        swap: held.swap,
    }
}

/// Which side an entity belongs to, as `sub_516670` answers it — reduced to the three cases the
/// chain actually branches on.
///
/// The original compares the raw integer against `4` ([`crate::logic::turn::Side::Player`]'s own
/// code) and, in the `Shipment` branch, masks it with `0xD`. See
/// [`crate::logic::squad::side_of`] for why nothing in this port can produce
/// [`TargetSide::Enemy`] yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetSide {
    Player,
    Enemy,
    Other,
}

/// What the SELECTED unit is, as far as the chain cares — the three questions `sub_573360` asks
/// about it before it ever looks at the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// Which visitor slot the selected entity dispatches to: slot 3 `sub_573360` for a human,
    /// slot 1 `sub_573620` for everything else (a vehicle, a trader).
    pub is_human: bool,
    /// `sub_515EE0(sub_538050(sel))` — the selected body is SEATED IN a vehicle. The very first
    /// test of the human visitor, and it overrides every modifier.
    pub in_vehicle: bool,
    /// `sub_516A10(info, 32)` — an item of class 32 (a medikit) is in hand, which turns the Ctrl
    /// modifier from [`CursorManager::Attack`] into [`CursorManager::Treatment`].
    pub holds_treatment_item: bool,
}

/// What `e->vtable[7]` (`call dword ptr [eax + 0x1c]`, `0x5734E7`) answered: who is riding the
/// entity under the cursor, or what is inside it.
///
/// ⚠️ The slot's real NAME is unrecovered (recon UNRESOLVED §11.7); the branching off it is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarrierTarget {
    /// `sub_517300(sub_5B23E0(v))` — the same "is this a robot" predicate
    /// [`crate::logic::hack::is_robot`] wraps.
    pub is_robot: bool,
    /// `sub_517340(sub_5B23E0(v))` — the neighbouring predicate that gates the Shipment branch.
    pub is_shipment: bool,
    /// `sub_516670(v) == 4`.
    pub side: TargetSide,
    /// `sub_516670(v)` raw, for the `test al, 0xD` at `0x573542`.
    ///
    /// ⚠️ That mask is applied to a value the rest of the function compares for EQUALITY against
    /// `4`, so it looks like the residue of a `switch`; what it means is UNRESOLVED (recon §11.2).
    /// It is reproduced literally rather than reinterpreted.
    pub side_code: i32,
}

/// The entity under the cursor, reduced to the five questions the visitors ask about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityTarget {
    /// `sub_59C750(e) == sub_59C750(sel)` (`0x5734AC`) — an identity comparison through a getter,
    /// **not** a team comparison.
    pub is_selected: bool,
    /// `sub_516670(e)`, used as `4 * (side == Player) + 1` at `0x573570`.
    pub side: TargetSide,
    /// `sub_5767A0(sub_576080(sel, e))` — "is `e` an enemy OF `sel`". A relation between the two,
    /// not a property of `e`: the one call site feeds it the same predicate the port already
    /// reproduces ([`crate::level::scene::GameScene`]'s `hostile_between`, ⭐ R7), so hovering a
    /// hostile gives the Attack cursor exactly as the original does — without Ctrl.
    pub hostile: bool,
    /// `e->vtable[7]` — see [`CarrierTarget`]. `None` when the entity is not in the registry at
    /// all; ⭐ `N2` filled it in, so both branches below are reachable now (before that this port
    /// passed a literal `None` and neither was).
    pub carrier: Option<CarrierTarget>,
}

/// What the frame's `CursorDeviceImp` snapshot found under the pointer, in the order the visitors
/// interrogate it: `entity()`, then `hex()`, then `name()`.
///
/// ⚠️ [`CursorTarget::Hex`] and [`CursorTarget::Named`] are exclusive here while the original's
/// snapshot could in principle carry both flags at once — it tests `hex()` FIRST (`0x573591`), so
/// collapsing them this way keeps the same answer for every state this port's own pick can
/// produce ([`crate::logic::pick::Pick`] returns exactly one of body / hex / miss).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorTarget {
    /// No entity, no hex, no name — the trace's own MISS.
    Nothing,
    /// No entity and no hex, but `device->name(&s)` answered. `walkable` is `sub_5239C0(s)`:
    /// true → [`CursorManager::Move`], false → [`CursorManager::Use`].
    ///
    /// ⚠️ `sub_5239C0` itself is UNRESOLVED (recon §11.3); no caller in this port produces this
    /// variant yet.
    Named { walkable: bool },
    /// `device->hex(nullptr)` answered and there is no entity.
    Hex,
    /// `device->entity()` answered.
    Entity(EntityTarget),
}

/// ⭐ `UsualCursorSelector::select` (`sub_56ED30`) — the three top-level gates, then the visitor.
///
/// ```text
/// 0x56ED43  call [eax+0x14]        ; device->widget(0)  -> 2 Menu
/// 0x56ED60  mov eax, [eax+0x30]    ; GameForm+0x30, the selection -> 5 Select when null
/// 0x56ED80  call [eax+0x10]        ; adviser->rotate()  -> 6 Rotate
/// 0x56ED95  mov [esi+8], 0         ; result = 0 (Null) unless the visitor writes one
/// 0x56EDA8  call [edx+0x10]        ; sel->accept(visitor)
/// ```
///
/// `selection == None` IS `GameForm+0x30 == nullptr`, which is why the whole [`Selection`] is an
/// `Option` rather than a struct with a `has_selection` flag: the original cannot ask any of the
/// three questions in [`Selection`] without a selected entity to ask them of.
#[must_use]
pub fn select_manager(
    over_ui: bool,
    selection: Option<Selection>,
    modifiers: Modifiers,
    target: CursorTarget,
) -> CursorManager {
    if over_ui {
        return CursorManager::Menu;
    }
    let Some(selection) = selection else {
        return CursorManager::Select;
    };
    if modifiers.rotate {
        return CursorManager::Rotate;
    }
    if selection.is_human {
        visit_human(selection, modifiers, target)
    } else {
        visit_vehicle(modifiers, target)
    }
}

/// `UsualCursorSelector`'s EntityVisitor slot 3, `sub_573360` — the selected unit is a person.
///
/// The order below is the instruction order, and it matters: **every modifier is tested before the
/// target is classified at all**, which is why a port that classified first could never reach
/// `Treatment`, `Swap`, `Hack` or a modifier-driven `Attack`.
///
/// ```text
/// 0x573396  call 0x515EE0          ; seated in a vehicle?
/// 0x5733B2    cmp eax, 4           ;   ...cursor on our own side -> 5 Select
/// 0x5733BB    mov [edi+4], 8       ;   ...otherwise             -> 8 Landing
/// 0x5733DE  call [eax+0xC]         ; adviser->attack()  (Ctrl)
/// 0x5733E8    call 0x516A10(,0x20) ;   class-32 item in hand?
/// 0x5733ED    neg/sbb/and 3/add 7  ;   -> 10 Treatment, else 7 Attack
/// 0x573416  call [eax+0x14]        ; adviser->swap()    (G)   -> 11
/// 0x57343F  call [eax+4]           ; adviser->use_()    (Alt) -> 1
/// 0x573468  call [eax+8]           ; adviser->hack()    (H)   -> 3
/// 0x57348E  call [eax+4]           ; device->entity()
/// ```
///
/// The `neg/sbb/and/add` idiom is a branchless `has_item ? 10 : 7`, verified instruction by
/// instruction: `sub_516A10` non-zero sets the carry, `sbb eax, eax` makes `-1`, `and eax, 3`
/// makes `3`, `add eax, 7` makes `10`.
#[must_use]
pub fn visit_human(
    selection: Selection,
    modifiers: Modifiers,
    target: CursorTarget,
) -> CursorManager {
    // `sub_515EE0` -- and this branch beats the modifiers, not the other way round.
    if selection.in_vehicle {
        return match target {
            CursorTarget::Entity(EntityTarget {
                side: TargetSide::Player,
                ..
            }) => CursorManager::Select,
            _ => CursorManager::Landing,
        };
    }
    if modifiers.attack {
        return if selection.holds_treatment_item {
            CursorManager::Treatment
        } else {
            CursorManager::Attack
        };
    }
    if modifiers.swap {
        return CursorManager::Swap;
    }
    if modifiers.use_ {
        return CursorManager::Use;
    }
    if modifiers.hack {
        return CursorManager::Hack;
    }
    match target {
        CursorTarget::Entity(entity) => {
            // `0x5734AE`: hovering ourselves leaves the result at its initial 0 -- the visitor
            // simply returns.
            if entity.is_selected {
                return CursorManager::Null;
            }
            // `0x5734BF`: sub_5767A0(sub_576080(sel, e)).
            if entity.hostile {
                return CursorManager::Attack;
            }
            if let Some(carrier) = entity.carrier {
                // `0x5734F9`: a friendly robot is SELECTED rather than used...
                if carrier.is_robot && carrier.side == TargetSide::Player {
                    return CursorManager::Select;
                }
                // `0x573532`/`0x573542`: ...and a shipment-carrying one offers the cargo cursor.
                if carrier.is_shipment && carrier.side_code & 0x0D != 0 {
                    return CursorManager::Shipment;
                }
            }
            // `0x573570`: lea ecx, [ecx*4 + 1] over `side == Player`.
            side_manager(entity.side)
        }
        // `0x573598`: device->hex(nullptr) is asked BEFORE the name.
        CursorTarget::Hex => CursorManager::Move,
        // `0x5735DF`: sub_5239C0(name) ? 4 : 1 -- `cmovne` over (1, 4).
        CursorTarget::Named { walkable } => {
            if walkable {
                CursorManager::Move
            } else {
                CursorManager::Use
            }
        }
        // No entity, no hex, no name: the result stays at the 0 `sub_56ED30` initialised it to.
        CursorTarget::Nothing => CursorManager::Null,
    }
}

/// `UsualCursorSelector`'s EntityVisitor slot 1, `sub_573620` — the selected unit is a VEHICLE (or
/// anything else that is not a person).
///
/// Half the length of [`visit_human`] and it never offers `Use`, `Hack`, `Landing`, `Shipment`,
/// `Treatment` or `Swap`: only the Ctrl modifier is consulted, and an entity that is neither
/// hostile nor on the player's own side leaves the result at `0` — a vehicle cannot "use" anything.
///
/// ```text
/// 0x57362E  call [eax+0xC]   ; adviser->attack() -> 7
/// 0x573646  call [eax+4]     ; device->entity(); null -> 0x5736A0
/// 0x573661  cmp esi, eax     ; the selected one itself -> result stays 0
/// 0x573671  call 0x5767A0    ; hostile -> 7
/// 0x57368E  cmp eax, 4       ; own side -> 5, otherwise result stays 0
/// 0x5736AA  call [eax+0x10]  ; no entity: hex -> 4, otherwise 0
/// ```
#[must_use]
pub fn visit_vehicle(modifiers: Modifiers, target: CursorTarget) -> CursorManager {
    if modifiers.attack {
        return CursorManager::Attack;
    }
    match target {
        CursorTarget::Entity(entity) => {
            if entity.is_selected {
                CursorManager::Null
            } else if entity.hostile {
                CursorManager::Attack
            } else if entity.side == TargetSide::Player {
                CursorManager::Select
            } else {
                CursorManager::Null
            }
        }
        CursorTarget::Hex => CursorManager::Move,
        // `sub_573620` has no `device->name` call at all: a name is nothing to a vehicle.
        CursorTarget::Named { .. } | CursorTarget::Nothing => CursorManager::Null,
    }
}

/// `0x573568`..`0x573570`, the branchless tail of the human visitor:
///
/// ```text
/// xor ecx, ecx
/// cmp eax, 4          ; sub_516670(e) == Side::Player
/// sete cl
/// lea ecx, [ecx*4 + 1]
/// ```
///
/// i.e. `4 * (side == Player) + 1` — `5` (Select) for our own team, `1` (Use) for everybody else.
#[must_use]
pub fn side_manager(side: TargetSide) -> CursorManager {
    match side {
        TargetSide::Player => CursorManager::Select,
        TargetSide::Enemy | TargetSide::Other => CursorManager::Use,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUMAN: Selection = Selection {
        is_human: true,
        in_vehicle: false,
        holds_treatment_item: false,
    };
    const MEDIC: Selection = Selection {
        holds_treatment_item: true,
        ..HUMAN
    };
    const SEATED: Selection = Selection {
        in_vehicle: true,
        ..HUMAN
    };
    const VEHICLE: Selection = Selection {
        is_human: false,
        ..HUMAN
    };

    const NONE: Modifiers = Modifiers {
        use_: false,
        hack: false,
        attack: false,
        rotate: false,
        swap: false,
    };

    fn entity(is_selected: bool, side: TargetSide, hostile: bool) -> CursorTarget {
        CursorTarget::Entity(EntityTarget {
            is_selected,
            side,
            hostile,
            carrier: None,
        })
    }

    const SELF: CursorTarget = CursorTarget::Entity(EntityTarget {
        is_selected: true,
        side: TargetSide::Player,
        hostile: false,
        carrier: None,
    });
    const ENEMY: CursorTarget = CursorTarget::Entity(EntityTarget {
        is_selected: false,
        side: TargetSide::Enemy,
        hostile: true,
        carrier: None,
    });
    const FRIEND: CursorTarget = CursorTarget::Entity(EntityTarget {
        is_selected: false,
        side: TargetSide::Player,
        hostile: false,
        carrier: None,
    });
    const STRANGER: CursorTarget = CursorTarget::Entity(EntityTarget {
        is_selected: false,
        side: TargetSide::Other,
        hostile: false,
        carrier: None,
    });

    const EVERY_TARGET: [CursorTarget; 6] = [
        CursorTarget::Nothing,
        CursorTarget::Hex,
        CursorTarget::Named { walkable: true },
        SELF,
        ENEMY,
        FRIEND,
    ];

    #[test]
    fn the_array_is_thirteen_managers_and_the_index_is_the_originals_own() {
        assert_eq!(CursorManager::ALL.len(), 13);
        for (index, manager) in CursorManager::ALL.into_iter().enumerate() {
            assert_eq!(manager.index() as usize, index);
            assert_eq!(CursorManager::from_index(index as u8), Some(manager));
        }
        assert_eq!(CursorManager::from_index(13), None);
        // The one the brief forgot, and it is index ZERO -- what hovering yourself resolves to.
        assert_eq!(CursorManager::from_index(0), Some(CursorManager::Null));
    }

    #[test]
    fn over_the_ui_beats_everything_including_every_modifier() {
        let all = Modifiers {
            use_: true,
            hack: true,
            attack: true,
            rotate: true,
            swap: true,
        };
        for target in EVERY_TARGET {
            for selection in [None, Some(HUMAN), Some(VEHICLE)] {
                assert_eq!(
                    select_manager(true, selection, all, target),
                    CursorManager::Menu
                );
            }
        }
    }

    #[test]
    fn nothing_selected_beats_every_modifier_except_the_ui() {
        let all = Modifiers {
            use_: true,
            hack: true,
            attack: true,
            rotate: true,
            swap: true,
        };
        for target in EVERY_TARGET {
            assert_eq!(
                select_manager(false, None, all, target),
                CursorManager::Select,
                "GameForm+0x30 == nullptr is tested before the adviser"
            );
        }
    }

    #[test]
    fn shift_is_tested_before_the_visitor_runs_at_all() {
        let rotate = Modifiers {
            rotate: true,
            ..NONE
        };
        for target in EVERY_TARGET {
            for selection in [HUMAN, VEHICLE, SEATED, MEDIC] {
                assert_eq!(
                    select_manager(false, Some(selection), rotate, target),
                    CursorManager::Rotate,
                    "{selection:?} {target:?}"
                );
            }
        }
    }

    /// ⭐ The regression this whole block exists for: with the modifiers modelled, all five of the
    /// managers a modifier selects are reachable, and each beats the target classification.
    #[test]
    fn each_modifier_wins_over_whatever_the_cursor_is_on() {
        let cases = [
            (
                Modifiers {
                    attack: true,
                    ..NONE
                },
                HUMAN,
                CursorManager::Attack,
            ),
            (
                Modifiers {
                    attack: true,
                    ..NONE
                },
                MEDIC,
                CursorManager::Treatment,
            ),
            (Modifiers { swap: true, ..NONE }, HUMAN, CursorManager::Swap),
            (Modifiers { use_: true, ..NONE }, HUMAN, CursorManager::Use),
            (Modifiers { hack: true, ..NONE }, HUMAN, CursorManager::Hack),
        ];
        for (modifiers, selection, expected) in cases {
            for target in EVERY_TARGET {
                assert_eq!(
                    select_manager(false, Some(selection), modifiers, target),
                    expected,
                    "{modifiers:?} {target:?}"
                );
            }
        }
    }

    #[test]
    fn the_modifiers_are_tested_in_the_originals_own_order() {
        let all = Modifiers {
            use_: true,
            hack: true,
            attack: true,
            rotate: false,
            swap: true,
        };
        // Ctrl first...
        assert_eq!(
            visit_human(HUMAN, all, CursorTarget::Hex),
            CursorManager::Attack
        );
        // ...then G...
        let no_ctrl = Modifiers {
            attack: false,
            ..all
        };
        assert_eq!(
            visit_human(HUMAN, no_ctrl, CursorTarget::Hex),
            CursorManager::Swap
        );
        // ...then Alt...
        let no_swap = Modifiers {
            swap: false,
            ..no_ctrl
        };
        assert_eq!(
            visit_human(HUMAN, no_swap, CursorTarget::Hex),
            CursorManager::Use
        );
        // ...and H last of the five.
        let only_hack = Modifiers {
            use_: false,
            ..no_swap
        };
        assert_eq!(
            visit_human(HUMAN, only_hack, CursorTarget::Hex),
            CursorManager::Hack
        );
    }

    /// The branch the port used to miss entirely: being SEATED in a vehicle overrides the
    /// modifiers, not the other way round.
    #[test]
    fn a_seated_body_offers_landing_over_every_modifier() {
        let all = Modifiers {
            use_: true,
            hack: true,
            attack: true,
            rotate: false,
            swap: true,
        };
        for target in [CursorTarget::Nothing, CursorTarget::Hex, ENEMY, STRANGER] {
            assert_eq!(
                visit_human(SEATED, all, target),
                CursorManager::Landing,
                "{target:?}"
            );
        }
        // ...except when the cursor is on our OWN SIDE, which is Select instead. The gate is
        // `sub_516670(e) == 4` and nothing else -- verified against the bytes at `0x573396`:
        //
        // ```text
        // 0x573396  call 0x515EE0          ; seated?
        // 0x57339D  je   0x5733D6          ;   no -> the ordinary chain
        // 0x5733A4  call [eax+4]           ; device->entity()
        // 0x5733A9  je   0x5733BB          ;   nothing under the cursor -> 8 Landing
        // 0x5733AD  call 0x516670          ; side of that entity
        // 0x5733B2  cmp  eax, 4
        // 0x5733B5  je   0x57350E          ;   our own side -> 5 Select
        // 0x5733BB  mov  [edi+4], 8        ;   otherwise    -> 8 Landing
        // ```
        //
        // ⚠️ `is_selected` plays no part in it, so the SELECTED body itself takes the same branch
        // as any other friendly: `cmp eax, 4` is a side test, not an identity test. An earlier
        // revision of this test asserted `SELF -> Landing`, which contradicted both these bytes
        // and this module's own implementation.
        for target in [FRIEND, SELF] {
            assert_eq!(
                visit_human(SEATED, all, target),
                CursorManager::Select,
                "{target:?}"
            );
        }
    }

    #[test]
    fn the_bare_target_classification_is_unchanged_from_before() {
        assert_eq!(visit_human(HUMAN, NONE, SELF), CursorManager::Null);
        assert_eq!(visit_human(HUMAN, NONE, ENEMY), CursorManager::Attack);
        assert_eq!(visit_human(HUMAN, NONE, FRIEND), CursorManager::Select);
        assert_eq!(visit_human(HUMAN, NONE, STRANGER), CursorManager::Use);
        assert_eq!(
            visit_human(HUMAN, NONE, CursorTarget::Hex),
            CursorManager::Move
        );
    }

    /// ⚠️ The correction: with no entity and no hex the original asks for a NAME, and only the
    /// absence of a name is `Null`.
    #[test]
    fn a_named_object_is_move_or_use_and_only_a_nameless_miss_is_null() {
        assert_eq!(
            visit_human(HUMAN, NONE, CursorTarget::Named { walkable: true }),
            CursorManager::Move
        );
        assert_eq!(
            visit_human(HUMAN, NONE, CursorTarget::Named { walkable: false }),
            CursorManager::Use
        );
        assert_eq!(
            visit_human(HUMAN, NONE, CursorTarget::Nothing),
            CursorManager::Null
        );
    }

    #[test]
    fn a_friendly_robot_carrier_is_selected_and_a_shipment_one_offers_the_cargo_cursor() {
        let carried = |is_robot, is_shipment, side, side_code| {
            CursorTarget::Entity(EntityTarget {
                is_selected: false,
                side: TargetSide::Other,
                hostile: false,
                carrier: Some(CarrierTarget {
                    is_robot,
                    is_shipment,
                    side,
                    side_code,
                }),
            })
        };
        assert_eq!(
            visit_human(HUMAN, NONE, carried(true, false, TargetSide::Player, 4)),
            CursorManager::Select
        );
        // A robot on someone else's side falls through to the `4 * (side == Player) + 1` tail.
        assert_eq!(
            visit_human(HUMAN, NONE, carried(true, false, TargetSide::Other, 1)),
            CursorManager::Use
        );
        assert_eq!(
            visit_human(HUMAN, NONE, carried(false, true, TargetSide::Other, 1)),
            CursorManager::Shipment,
            "1 & 0xD != 0"
        );
        // `test al, 0xD` -- side code 2 has no bit in common with the mask.
        assert_eq!(
            visit_human(HUMAN, NONE, carried(false, true, TargetSide::Other, 2)),
            CursorManager::Use
        );
    }

    #[test]
    fn a_selected_vehicle_offers_a_much_shorter_menu() {
        // Ctrl still attacks...
        assert_eq!(
            visit_vehicle(
                Modifiers {
                    attack: true,
                    ..NONE
                },
                CursorTarget::Nothing
            ),
            CursorManager::Attack
        );
        // ...but the other four modifiers are never consulted at all.
        for modifiers in [
            Modifiers { use_: true, ..NONE },
            Modifiers { hack: true, ..NONE },
            Modifiers { swap: true, ..NONE },
        ] {
            assert_eq!(
                visit_vehicle(modifiers, CursorTarget::Hex),
                CursorManager::Move,
                "{modifiers:?}"
            );
        }
        assert_eq!(visit_vehicle(NONE, SELF), CursorManager::Null);
        assert_eq!(visit_vehicle(NONE, ENEMY), CursorManager::Attack);
        assert_eq!(visit_vehicle(NONE, FRIEND), CursorManager::Select);
        // The one real difference from the human chain: a stranger is NOT `Use` here.
        assert_eq!(visit_vehicle(NONE, STRANGER), CursorManager::Null);
        assert_eq!(
            visit_vehicle(NONE, CursorTarget::Named { walkable: true }),
            CursorManager::Null,
            "sub_573620 never calls device->name"
        );
    }

    /// ⭐ Портовая добавка (НЕ оригинал): Cmd/Win — второй физический источник `use_`.
    /// Оригинал читает только Alt (`sub_56DCE0`); Wine на macOS доставляет владельцу Cmd
    /// как `VK_MENU`, поэтому «Cmd+клик = использовать» обязан работать и в нативном порту.
    #[test]
    fn cmd_is_a_second_physical_source_of_use_and_of_nothing_else() {
        let held = HeldKeys {
            logo: true,
            ..HeldKeys::default()
        };
        let modifiers = adviser(held, StickyModes::default());
        assert!(modifiers.use_, "Cmd держит use_, как Alt");
        assert!(!modifiers.hack && !modifiers.attack && !modifiers.rotate && !modifiers.swap);
        // И в цепочке выбора это тот же Use: над ЛЮБЫМ гексом, не только над объектом.
        assert_eq!(
            select_manager(false, Some(HUMAN), modifiers, CursorTarget::Hex),
            CursorManager::Use
        );
    }

    #[test]
    fn the_adviser_ors_the_held_key_with_the_hud_mode_button() {
        let nothing = StickyModes::default();
        assert_eq!(adviser(HeldKeys::default(), nothing), Modifiers::default());

        let held = HeldKeys {
            alt: true,
            logo: false,
            ctrl: true,
            shift: true,
            hack: true,
            swap: true,
        };
        assert_eq!(
            adviser(held, nothing),
            Modifiers {
                use_: true,
                hack: true,
                attack: true,
                rotate: true,
                swap: true,
            }
        );

        // The sticky half needs BOTH the bit and a selected body that can act.
        let armed = StickyModes {
            bits: STICKY_USE | STICKY_HACK | STICKY_ATTACK,
            selected_can_act: true,
        };
        assert_eq!(
            adviser(HeldKeys::default(), armed),
            Modifiers {
                use_: true,
                hack: true,
                attack: true,
                // Neither of these two has a HUD button at all.
                rotate: false,
                swap: false,
            }
        );
        let idle = StickyModes {
            selected_can_act: false,
            ..armed
        };
        assert_eq!(adviser(HeldKeys::default(), idle), Modifiers::default());
    }

    /// The hack mode is a MODIFIER, not an override: it loses to the UI, to "nothing selected",
    /// to Shift, to being seated in a vehicle, and to Ctrl and G — all of which an earlier
    /// revision of this module let it beat.
    #[test]
    fn the_hack_mode_bit_loses_to_everything_that_is_tested_before_it() {
        let hack = adviser(
            HeldKeys::default(),
            StickyModes {
                bits: STICKY_HACK,
                selected_can_act: true,
            },
        );
        assert!(hack.hack);
        assert_eq!(
            select_manager(true, Some(HUMAN), hack, CursorTarget::Hex),
            CursorManager::Menu
        );
        assert_eq!(
            select_manager(false, None, hack, CursorTarget::Hex),
            CursorManager::Select
        );
        assert_eq!(
            select_manager(
                false,
                Some(HUMAN),
                Modifiers {
                    rotate: true,
                    ..hack
                },
                CursorTarget::Hex
            ),
            CursorManager::Rotate
        );
        assert_eq!(
            select_manager(false, Some(SEATED), hack, CursorTarget::Hex),
            CursorManager::Landing
        );
        assert_eq!(
            select_manager(
                false,
                Some(HUMAN),
                Modifiers {
                    attack: true,
                    ..hack
                },
                CursorTarget::Hex
            ),
            CursorManager::Attack
        );
        // ...and with all of those out of the way it finally wins.
        assert_eq!(
            select_manager(false, Some(HUMAN), hack, CursorTarget::Hex),
            CursorManager::Hack
        );
        // A vehicle never hacks, whatever the bit says.
        assert_eq!(
            select_manager(false, Some(VEHICLE), hack, CursorTarget::Hex),
            CursorManager::Move
        );
    }

    #[test]
    fn every_manager_the_selector_can_produce_is_actually_produced_by_some_state() {
        let mut reached = std::collections::BTreeSet::new();
        let selections = [HUMAN, MEDIC, SEATED, VEHICLE];
        let carriers = [
            None,
            Some(CarrierTarget {
                is_robot: true,
                is_shipment: false,
                side: TargetSide::Player,
                side_code: 4,
            }),
            Some(CarrierTarget {
                is_robot: false,
                is_shipment: true,
                side: TargetSide::Other,
                side_code: 1,
            }),
        ];
        for over_ui in [false, true] {
            for selection in [None].into_iter().chain(selections.map(Some)) {
                for bits in 0..32u8 {
                    let modifiers = Modifiers {
                        use_: bits & 1 != 0,
                        hack: bits & 2 != 0,
                        attack: bits & 4 != 0,
                        rotate: bits & 8 != 0,
                        swap: bits & 16 != 0,
                    };
                    for carrier in carriers {
                        for target in [
                            CursorTarget::Nothing,
                            CursorTarget::Hex,
                            CursorTarget::Named { walkable: false },
                            CursorTarget::Entity(EntityTarget {
                                is_selected: false,
                                side: TargetSide::Other,
                                hostile: false,
                                carrier,
                            }),
                            entity(true, TargetSide::Player, false),
                            entity(false, TargetSide::Enemy, true),
                            entity(false, TargetSide::Player, false),
                        ] {
                            reached.insert(select_manager(over_ui, selection, modifiers, target));
                        }
                    }
                }
            }
        }
        let mut expected: std::collections::BTreeSet<CursorManager> =
            CursorManager::ALL.into_iter().collect();
        // The one index the selection chain genuinely cannot produce (module doc).
        expected.remove(&CursorManager::Debug);
        assert_eq!(
            reached, expected,
            "twelve of the thirteen must be reachable"
        );
    }

    #[test]
    fn the_refusal_picture_is_the_universal_no_except_for_attack() {
        assert_eq!(
            CursorManager::Attack.refused_kind(),
            CursorKind::CannotAttack
        );
        for manager in CursorManager::ALL {
            if manager != CursorManager::Attack {
                assert_eq!(manager.refused_kind(), CursorKind::CannotMove);
            }
        }
        assert_eq!(
            CursorManager::Select.accepted_kind(),
            Some(CursorKind::Select)
        );
        assert_eq!(
            CursorManager::Move.accepted_kind(),
            CursorManager::Rotate.accepted_kind()
        );
        // `NullCursorMgr::test` is `xor al, al; ret` -- it has no accepting state to paint.
        assert_eq!(CursorManager::Null.accepted_kind(), None);
    }
}
