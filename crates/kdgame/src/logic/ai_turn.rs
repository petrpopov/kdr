//! M7.2: a computer side's TURN -- one behaviour-tree node per body, ticked every frame.
//!
//! [`super::ai_node`] recovered the leaf: a state machine that answers "what state am I in" from a
//! set of world questions. It answers nothing about WHO asks them, whose bodies they concern, or
//! what happens to the world afterwards. This module is that half, and it is the seam between the
//! recovered arithmetic and a running scene.
//!
//! # What the original does, and what this reproduces
//!
//! `sub_557040`: a computer side's turn is exactly ONE tick of its tree root per frame, and the
//! fraction that tick returns is the numerator of the progress bar (`sub_557040`'s own quotient,
//! recon note; a leaf weighs `1.0`, a `SubteamNode` the sum of its children).
//!
//! KDR-131 волна F1: корень воспроизведён как **`CompoundNode`** (`sub_596870`, тело целиком):
//!
//! * [`AiSide::order`] — список детей (`this+1`): по листу на тело стороны, порядок
//!   ВСТАВКИ (первое появление тела в `side_bodies`, ≙ спавн);
//! * [`AiSide::cursor`] — курсор (`this+2`): ровно ОДИН ребёнок получает полный кадр,
//!   остальные обслуживаются [`AiSide::service`] (`sub_5969D0`: reep остановленных с
//!   фиксапом курсора + `tick(NULL)` некурсорных — сброс фазы диспетчера,
//!   [`super::ai_node::LeafNode::tick_null`]);
//! * [`AiSide::completed_weight`] — накопитель `this+12`: завершённый ребёнок приносит
//!   свой вес (`slot4` = 1.0, `sub_59AE10`); `sub_557040` делит на вес корня — это
//!   ЗНАМЕНАТЕЛЬ полосы прогресса ([`AiSide::fraction_of`]);
//! * `sub_5B8750`, пре-гейт листа, — активность КОНКРЕТНОГО узла: у настоящего мира это
//!   [`AiWorld::activity_owner`] ([`Sensed::previous_action_busy`] отвечает
//!   `owner == Some(body)`); ходящий ребёнок держит курсор на себе, пока играет.
//!
//! # What is this port's own, and is NOT recovered
//!
//! ⚠️ **Подкоманды (`SubteamNode`) не воспроизводимы.** Вставка листьев data-driven из
//! `ai.txt` (`subteam`), и точная связка «контекст → узел дерева» в корпусе не собрана:
//! у порта плоский список «лист на тело», архитектура order/cursor/completed_weight готова
//! к рекурсивному обобщению, когда связка будет дочитана. Записано в
//! `oracle/KNOWN_DIVERGENCES.md`.
//!
//! ⚠️ **The state BODIES are not recovered at all** -- recon note `0x59CCE0` reads the dispatcher
//! and the transitions, and every handler's body (0.6-2.7 KB each) is unread. So what a node in
//! [`State::Attack`] actually DOES to the world is this port's own minimum: fire the weapon the
//! same [`super::attack::resolve_shot`] the player's own key fires, and walk toward the target when
//! there is no line to it. Nothing here claims to be the original's behaviour beyond the state it
//! is done in.
//!
//! ⚠️ **One action per side per frame — и ровно один активный ребёнок.** Оригинал показывает
//! ИИ-ход тело за телом — для того существуют скрытая камера и полоса прогресса; у порта тоже
//! один движок ([`super::movement`] не имеет очереди). Курсор даёт это из контракта движка:
//! кадр получает только `order[cursor]`; его «нога» (патруль/возврат/подход) отмечает тело
//! сыгравшим в тот же кадр, но курсор отпускает тело, лишь когда его активность доиграла
//! ([`AiWorld::activity_owner`]) — так, как у движка держал бы ходящий ребёнок.
//!
//! ⚠️ **Patrolling is recovered only as far as its SHAPE.** `thinkPatrol` (`sub_5A13D0`, state `0`
//! of `PatrolEnemyNode`) picks a point through `sub_596A40(list, self, 0, &out, 22.0f)` -- a walk
//! over a list of objects computing distances -- and then sets the node walking. The radius `22.0`
//! is disassembler-grade (VA `0x697C30`, bytes `00 00 B0 41`). What the LIST holds and which
//! element it picks were not read, so [`AiWorld::wander`]'s own implementation chooses; the radius
//! is the original's.
//!
//! ⚠️ **A body that can neither shoot nor walk is declared played out**, which the original has no
//! equivalent for: its handlers reach subsystems that always have SOMETHING to answer. Without it a
//! side whose bodies see a target they cannot reach would hold the turn forever.

use std::collections::{BTreeMap, BTreeSet};

use super::activity::Interrupt;
use super::ai_bot::{BotAct, BotKind, BotNode, BotState, BotWorld, BotZone};
use super::ai_bus::{BusAct, BusNode, BusState, BusWorld, RouteCell};
use super::ai_civil::{AlarmistNode, AlarmistWorld};
use super::ai_node::{
    AssaultNode, AssaultState, CivilianAct, CivilianAttacker, CivilianNode, CivilianState,
    CivilianWorld, HexComparatorKind, Inputs, LeafNode, PatrolNode, PatrolState, PursuitTrigger,
    State, AI_ALERT_RANGE_ASSAULT, AI_ALERT_RANGE_FIXED, CURE_REACH,
};
use super::checkpoints::CheckPoint;
use super::movepoints::Gait;
use super::panic::{PanicPlayer, PanicState};

/// The port's own bound on how many frames one computer side may hold the turn WITHOUT PROGRESS.
///
/// The original has no such bound. The counter resets whenever ANYTHING moves -- a body playing
/// out, or an action being performed -- so a side of twenty patrolling bodies, each walking its
/// own leg, never approaches it however long the turn takes in wall-clock terms. Fifteen seconds
/// of a side doing nothing at all is a BUG, and [`SideTick::exhausted`] says so out loud rather
/// than ending the turn quietly.
pub const MAX_FRAMES_PER_TURN: u32 = 900;

/// The same bound for a side that is waiting on an activity it can SEE playing.
///
/// M8.1 split this out of [`MAX_FRAMES_PER_TURN`]. Once an unwatched AI walk stopped being
/// fast-forwarded (`GameScene::start_ai_move`), a perfectly healthy turn started spending hundreds
/// of consecutive frames with nothing to report: one body is walking, the rest are held off by
/// `previous_action_busy`, so no body plays out and no action is performed. Those frames are not
/// the stall the fifteen-second budget exists to catch.
///
/// They are not free either -- an activity that never finishes is a genuine hang -- so the wait has
/// its own, far larger ceiling: a minute and a half at sixty frames a second, well past the longest
/// route any body's move points can pay for, and still finite.
pub const MAX_FRAMES_WHILE_ACTION_PLAYS: u32 = 5400;

// The split only means anything while the waiting ceiling is the larger of the two -- checked at
// compile time, because a test asserting it would be asserting on two constants.
const _: () = assert!(MAX_FRAMES_WHILE_ACTION_PLAYS > MAX_FRAMES_PER_TURN);

/// M7.3: what PANIC has done to a body, in the terms the AI turn acts on.
///
/// [`super::panic`] recovers the four states and what each one does (its own module doc, from the
/// `*Behaviour` vtables). This is that result as the turn sees it -- a body whose mood is anything
/// but [`Mood::Normal`] does not think at all, exactly as in the original, where panic replaces the
/// player driving the body rather than feeding its behaviour tree.
///
/// ⚠️ What is NOT reproduced, and is not guessed: how a panicking body leaves the PLAYER's control
/// (`PanicPlayerImp` has no assignment site anywhere in the recon corpus). Only computer sides act
/// on their moods here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mood {
    #[default]
    Normal,
    /// `shock` -- frozen. The original freezes for about one second of game clock; this port has no
    /// activity timer for a body, so it loses the rest of its turn instead.
    Frozen,
    /// `panic` -- flee from whatever it can see.
    Fleeing,
    /// `berserk` -- attack. Reaches the same act as a calm body here, because the recovered
    /// difference (pick the best assault weapon and switch to it) needs a weapon-swap this port has
    /// no model for.
    Berserk,
}

/// Everything the AI asks the world about ONE body.
///
/// The names are [`Inputs`]'s, because that is what they become; what is missing from them is the
/// half of [`Inputs`] this port has no subsystem for at all (remembered enemy positions, the
/// interrupt field, the dropped-weapon search).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sensed {
    /// A previous action is still playing -- the machine is not entered at all this frame.
    pub previous_action_busy: bool,
    /// Whether this body can still do anything this turn. See [`Inputs::can_act`]'s own warning:
    /// one field stands in for two of the original's, and a `false` here also declares the turn
    /// played out.
    pub can_act: bool,
    /// KDR-147/D6, аудит §2.1: `sub_5B60F0` — ЧЕЛОВЕК ЛИ И СИДИТ ЛИ (`GraphHuman+48 == 1`, у
    /// порта [`super::movepoints::Stance::Crouch`]), НЕ запас MP. Техника («это не человек»)
    /// отвечает `false` всегда. Потребитель — `FixedEnemyNode::tick_attack` после исчерпания
    /// ignore-набора: сидит → встать (`sub_5B6D80`, [`Act::StandUp`]) и повторить попытку;
    /// не сидит → ветка завершения.
    pub is_sitting: bool,
    pub has_usable_weapon: bool,
    /// The body this one would attack, by the caller's own body index.
    pub target: Option<usize>,
    /// KDR-131: the NEXT visible target with this node's ignore list subtracted --
    /// `thinkAttack`'s difference set (`sub_5B7F10`). Filled by [`AiSide::tick`] from
    /// [`AiWorld::visible_targets`]; a `Some` here is what makes interrupt `1`
    /// ("нет линии огня") a RETARGET instead of a give-up.
    pub next_target: Option<usize>,
    /// KDR-131: a shot landed on this body or within `5.0` of it this turn -- the event-`6`
    /// handler `sub_59CDC0`, which writes `2` into the idle counter and makes the next
    /// `thinkBase` sweep at once. See [`crate::logic::ai_node::Inputs::shot_fired_nearby`].
    pub shot_fired_nearby: bool,
    /// KDR-131: the item cell `thinkMedkitTake` walks to -- `thinkBase`'s `sub_5B8840(this+64)`
    /// arm. See [`crate::logic::ai_node::Inputs::kit_site`].
    pub kit_site: Option<usize>,
    /// KDR-131 волна A: клетка ближайшего лежащего на земле оружия/патронов/гранаты —
    /// `sub_5B59A0(body, &cell)` «предмет рядом» (`thinkWeaponSearch`'s own question, маска
    /// классов 1|2|4, запрос БЕЗ ограничения радиуса — ближайший по планарной дистанции).
    /// `None`, пока мир не отвечает; потребитель — парковка клетки на узле перед состояниями
    /// `WeaponSearch`/`WeaponTake` (у движка тот же слот `+64/+68`, что и у аптечки).
    pub weapon_site: Option<usize>,
    /// The target can be fired at right now -- line of fire clear and the shot affordable.
    pub aimed_at_target: bool,
    /// M8.3: the body is TURNED onto its target closely enough to shoot -- the engine's own
    /// `AIM_EPSILON` test (`crate::logic::activity::is_turned_onto`, 6 degrees, quirk included).
    ///
    /// Separate from [`Self::aimed_at_target`] on purpose: `thinkAttack` checks the angle FIRST and
    /// queues a `RotateActivity` instead of the shot when it fails, so a body that has a clear line
    /// but is looking the wrong way turns this frame and fires on a later one.
    pub turned_onto_target: bool,
    /// A walkable route toward the target exists.
    pub route_to_target: bool,
    /// The body is where it belongs when it has nothing to attack.
    pub at_home: bool,
    /// M7.3: what panic has made of this body -- see [`Mood`].
    pub mood: Mood,
    /// M7.7: this body patrols when it has nothing to attack -- its `ai.txt` row says `patrol` or
    /// `patroltech`.
    pub patrols: bool,
    /// M9: this body is driven by a CIVILIAN node rather than a combat leaf -- `None` for every
    /// enemy behaviour. See [`CivilianBehaviour`].
    pub civilian: Option<CivilianBehaviour>,
    /// M9: this body is a VEHICLE -- one of the tech node classes. See [`Inputs::tech`]: it has no
    /// weapon-search state, and its weapon (if any) is its `tech.txt` row rather than an inventory.
    pub tech: bool,
    /// M11: this body is driven by `AssaultEnemyNode` (`ai.txt` type `assault` or `assaulttech`)
    /// rather than `FixedEnemyNode` -- see [`super::ai_node::AssaultNode`].
    ///
    /// It selects a different CLASS, not a flag inside the fixed leaf: nine states against six, two
    /// pursuit triggers the fixed class has none of, and no return-to-post state anywhere.
    pub assault: bool,
    /// KDR-131 хвост: `ai.txt`-тип `assaulttech` — тот же класс узла
    /// ([`super::ai_node::AssaultNode`], диспетчер `5AAEC0`), но его attack-ветка — СВОЁ
    /// тело `sub_5AB170`, а не `sub_5A5B10`: у него НЕТ ни гранатного гейта `5B7900`+
    /// `5B4310`, ни осанки по здоровью (callers `5B6D80`/`5B6D30`: только `59CEB0`, `5A5B10`,
    /// `5B8C20`). Оба рукава в [`AiSide::attack_chain`] гейтятся этим флагом.
    pub assault_tech: bool,
    /// M11: "в меня стреляли" -- see [`Inputs::shot_at`]. Only an assault node reads it.
    pub shot_at: bool,
    /// M11: "мне сообщили о враге" -- see [`Inputs::enemy_reported`].
    pub enemy_reported: bool,
    /// M11: which cell the target stands on, for the chase `thinkAttack` starts when the target
    /// disappears -- see [`Inputs::target_hex`].
    pub target_hex: Option<usize>,
    /// M12 (P1-11): `sub_5B6130(enemy, me)` -- **"can I engage him from where I am standing?"**,
    /// the gate that decides whether a stationary guard leaves its post at all.
    ///
    /// `FixedEnemyNode::thinkBase` asks it the instant it has picked a target and, on `true`, goes
    /// straight to `thinkAttack` without building any comparator:
    ///
    /// ```c
    /// if ( sub_5B6130(v66 /*enemy*/, *(this + 24) /*me*/) ) {
    ///   *(this + 40) = 2;   // state = thinkAttack
    ///   *(this + 12) = 2;   // the turn goes on
    ///   goto LABEL_47;      // ...and NO cell is chosen
    /// }
    /// ```
    ///
    /// ⚠️ **This port answers a WEAKER question than the engine, and that is a decision.** The
    /// engine's body is: the weapon must be loaded; its effective range after the spread penalty
    /// (`sub_527130` against `ai[+416]`) must cover the distance; and the hit chance
    /// (`sub_527930`) must reach `ai[+420]`. The last two are the same unread machinery as
    /// `AssaultHexComparator`'s K2/K3 (`docs/audit/recon-hex-comparators.md` §14), so what is
    /// carried here is the RANGE test alone -- `range >= dist(me, him)`, with `range` the very
    /// number the comparators gate on ([`crate::logic::ai_node::HexComparator::effective_range`]).
    ///
    /// Getting this wrong is not theoretical: standing in `aimed_at_target` for it (line of fire
    /// plus affordability) sent every armed guard on `h_house` walking eleven hexes at the player
    /// instead of shooting him, and the full test suite caught it where the unit tests could not.
    pub target_in_weapon_range: bool,
    /// KDR-7 (N3): **«моя команда засекла врага»** — `sub_5B4AC0` (the GROUP's visible-enemy
    /// set) answered non-empty for this body's subteam. Asked only when the body's own vision
    /// found nothing (`thinkBase`'s branch order), and its answer then FEEDS the target:
    /// [`Self::target`] carries the group's report and [`Self::group_spotted_enemy`] says whose
    /// report it was -- the split `FixedEnemyNode::thinkBase` itself builds its comparator
    /// branch on (own set -> `Assault`, group set -> `Fixed`).
    pub group_spotted_enemy: bool,
    /// KDR-131 волна C: граната в запасе (`sub_5B7900`-вопрос без переключения) — вторая
    /// половина гейта вооружённости патруля. Техника и остальные классы не читают.
    pub has_grenade: bool,
    /// KDR-131 волна C: живая аптечка в запасе (`sub_5B5B70`, чистый запрос) — читают
    /// «нужно лечить» и снятие пациента `thinkCure`.
    pub has_medikit: bool,
    /// KDR-131 волна C: ближайший раненый союзник (`sub_5B5100 < 50.0`, не сам проситель).
    /// Писателя поля-пациента `+56` в корпусе не прочитано — мир отвечает кандидатом
    /// ([`Inputs::wounded_ally`]).
    pub wounded_ally: Option<usize>,
    /// KDR-131 волна C: клетка ближайшего лежащего предмета классов 35
    /// (`sub_5B57C0(me, &cell, 35)`) — вход в `thinkThingTake`.
    pub item_site: Option<usize>,
    /// KDR-131 волна C: тело снова смотрит на курс расстановки (разница < 6°,
    /// `dword_7088D0`) — выход `sub_5A8910`, возврат направления FixedTech.
    pub at_spawn_heading: bool,
}

/// M9: which civilian node the `ai.txt` `type` cell asks for.
///
/// The civilian factory (`sub_5526E0`) builds ten different things; these are the two shapes the
/// shipped `h_house` roster actually needs, and both are their own class with their own `tick`, not
/// a mode of the enemy leaf:
///
/// * `randomNPC(<n>)` -> `CivilianNode` (vtable `0x6953CC`, tick `sub_59A760`) carrying a
///   `CircleCheckPoints` -- [`CivilianBehaviour::Wanders`];
/// * `indifferent` -> `IndifferentNode` (`0x6954AC`, tick `sub_59AA50`) and `fixednpc` ->
///   `FixedNPCNode` (`0x695400`, tick `sub_59A9B0`) -- [`CivilianBehaviour::Still`].
///
/// # M12 (P1-14): the bots, the bus and the alarmist are modelled too
///
/// An earlier revision of this doc said "`AlarmistNode` and the three bot nodes are not modelled at
/// all and currently come through as [`CivilianBehaviour::Still`], which is a stand-in, not a
/// finding". They now have their own machines -- [`super::ai_bot`], [`super::ai_bus`],
/// [`super::ai_civil`] -- and `Still` means what it says again: `IndifferentNode` and `FixedNPCNode`
/// and nothing else. That is 43 placements of the shipped data taken off a stand-in.
///
/// One class of the civilian factory is deliberately still missing: **`FeralCarNode` is not
/// ported**, because `Scripts/Spawn/ai.txt` contains no `car(...)` row at all and no placement can
/// therefore ever ask for one. See `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
///
/// # M12 (P1-12): the eleven states are ported -- see [`CivilianNode`]
///
/// [`CivilianBehaviour::Wanders`] now selects a real `CivilianNode`, not a walk with a different
/// draw bolted onto the patrol leg. What it does, what it deliberately does not, and what each
/// omission costs are on that type and in `oracle/KNOWN_DIVERGENCES.md`.
///
/// Two corrections this made to the port's own earlier notes, both disassembler-grade:
///
/// * **State `0` is not "ходьба".** It is the per-tick DECISION handler and builds no route at
///   all; the walking lives in states `3`, `4` and `8`. Dispatcher case `1` is "end the turn"
///   (`*a2 = 1`, state back to `0`, fraction `1.0`).
/// * **The pause (states `5` and `2`) is not dead code.** An earlier revision of this doc called
///   it unreachable because the wait flag `[ebp-0xc]` of `sub_598A00` is never written. That is
///   true for `CircleCheckPoints` and ONLY for it: `sub_522F60`, the circle's slot 3, writes three
///   dwords and stops. The flag belongs to the ROUTE POINT, so an authored route (`setednpc`,
///   `bus`) can set it and the pause then runs. Right about the shipped `randomNPC` behaviour,
///   wrong about the cause -- and so wrong about any map that ships a route. The pause is ported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CivilianBehaviour {
    /// Walks to points drawn in a square of `+-spread` around where it was placed --
    /// [`crate::logic::checkpoints::CirclePoints`].
    Wanders { spread: i32 },
    /// KDR-131 волна D: `IndifferentNode` (`sub_59AA50`) — паника-подготовка/ожидание/
    /// завершение. Раз в ход тело отдаётся `PanicPlayerImp` (`sub_5AD060`), кадр держится,
    /// пока реакция играет (`sub_5AD010`), затем ход сдаётся. Поиска оружия у класса НЕТ
    /// (recon-contracts §7.1) — в боевую машину он не попадает никогда.
    Indifferent,
    /// Hands the turn straight back without moving. `fixednpc` only: `sub_59A9B0` does
    /// literally nothing but re-arm its idle clock, and its callees include NO panic call
    /// -- the gate below is `Indifferent`'s alone, which is the whole difference between
    /// the two `Still` classes.
    Still,
    /// M12 (P1-14): `a_bot` / `t_bot` / `r_bot` -- [`super::ai_bot::BotNode`]. 22 placements.
    Bot { kind: BotKind },
    /// M12 (P1-14): `bus(<name>)` -- [`super::ai_bus::BusNode`]. 15 placements, and see that
    /// module's caveat: the route behind the name does not resolve yet.
    Bus,
    /// M12 (P1-14): `alarmist` -- [`super::ai_civil::AlarmistNode`]. 6 placements. Not a state
    /// machine: it forces itself into `shock` every turn and lets `panic.txt` do the rest.
    Alarmist,
}

/// What the side actually did to the world this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Fire {
        body: usize,
        target: usize,
    },
    Approach {
        body: usize,
        target: usize,
    },
    /// M12: a body walking to the firing cell its `HexComparator` chose -- `|F|thinkAttack:
    /// выбираем лучшую точку и идем в нее` (`0x695E24`).
    ///
    /// Distinct from [`Act::Approach`] on purpose: an approach walks AT the target, and a
    /// reposition walks to a cell picked out of the node's own cached candidate list. Only
    /// `AssaultEnemyNode` ever approaches.
    Reposition {
        body: usize,
        target: usize,
    },
    /// M7.3: a panicking body running away from what it can see.
    Flee {
        body: usize,
        from: usize,
    },
    /// M7.3: a body in shock, which loses the rest of its turn where it stands.
    Frozen {
        body: usize,
    },
    /// M8.3: a body turning on the spot to face its target before it can shoot.
    Turn {
        body: usize,
        target: usize,
    },
    /// KDR-131: a body with no line of fire to its current target put that target into the node's
    /// ignore list and re-focused on the next visible one -- `thinkAttack`'s interrupt-`1` branch
    /// ("нет линии огня - добавляем врага в список игнорирования"). Its own report and NOT
    /// [`Act::GaveUp`], because the node stays in [`State::Attack`] and fires on a later frame.
    Retarget {
        body: usize,
        ignored: usize,
    },
    /// KDR-131: `thinkMedkitTake`'s arrival line -- "мы подошли к аптечке - возьмем, если сможем"
    /// (`sub_5B64B0`). The node moves on to `Return2Base` either way; the report says whether the
    /// pickup happened.
    TakeKit {
        body: usize,
        taken: bool,
    },
    /// KDR-147/D6: «встать» — `sub_5B6D80`, да-ветка `sub_5B60F0` в `Fixed::thinkAttack` после
    /// исчерпания ignore-набора (аудит §2.1: тот предикат — «человек и сидит», не MP). Узел при
    /// этом уже очистил ignore и держит `phase = 2`: встав, кадр спустя тело перерешает с полным
    /// набором — у стоящего линия огня может открыться.
    StandUp {
        body: usize,
    },
    /// KDR-131 хвост (B6): «сесть» — `sub_5B6D30`, не-да ветка `sub_5B60F0` в
    /// `Fixed::thinkAttack`: игнор-набор исчерпан, боец не сидит — сесть и сдать ход
    /// (`phase = 3`). Узел при этом уже поставил `phase = TurnPhase::Spent`; мир отказал
    /// по MP или нет — ход всё равно сдан, отчёт только фиксирует попытку.
    SitDown {
        body: usize,
    },
    /// M8.5: a body turning through one leg of its look-round sweep.
    Sweep {
        body: usize,
        leg: u32,
    },
    /// M7.7: a patrolling body walking to a point near itself, having nothing to attack.
    ///
    /// M12 (P1-12): also a CIVILIAN walking -- states `3`, `4` and `8` of `CivilianNode` all queue
    /// the same `MoveActivity` mask (`0x27`), and the three are told apart by the node's state, not
    /// by this report.
    Patrol {
        body: usize,
    },
    /// M12 (P1-12): a civilian turning onto the heading its route point named -- `sub_598A00`'s
    /// `sub_5AE170(body, facing, 3)`.
    ///
    /// Separate from [`Act::Turn`] because there is no target: the heading comes out of the
    /// `CheckPoints` object with the cell, and the body may well be looking at nothing at all.
    CivilianTurn {
        body: usize,
    },
    /// M11: an `assault` body CHASING -- walking to the cell where it last saw, was shot by, or was
    /// told about an enemy. `FixedEnemyNode` never produces this act, because it has no
    /// `thinkPursuit` and its own dead ends walk it back to its post instead.
    Pursue {
        body: usize,
        cell: usize,
    },
    /// M12 (P1-14): a `r_bot` "repairing" -- `sub_5B71F0` at the point `(x + 1, y + 1, z + 1)` off
    /// its own position. Its own act because it is not a shot AT anybody, and reporting it as
    /// [`Act::Fire`] would need a target that does not exist.
    Repair {
        body: usize,
    },
    /// M12 (P1-14): a bus at a stop putting its passengers down -- `sub_598770`.
    DropPassengers {
        body: usize,
    },
    /// The body had a state to act in but the world refused every action it could take, so it was
    /// declared played out -- this module's own doc on why that exists.
    GaveUp {
        body: usize,
    },
    /// KDR-131 волна A: тело добралось до клетки предмета и выполнило хвост `sub_5B8460`
    /// (подбор в радиусе 1.5, граната/экипировка компаратором, нормализация ≤2). `taken`
    /// говорит, удалось ли что-то подобрать; узел в любом случае уходит из `WeaponTake`
    /// (фиксированный лист — к `Return2Base`, штурмовой — в `thinkFixed`).
    TakeWeapon {
        body: usize,
        taken: bool,
    },
    /// KDR-131 волна C: хвост `thinkThingTake` на точке сбора — тройня подбора
    /// (`sub_5B6320`/`sub_5B64B0`/`sub_5B6640`) и нормализация ≤2 стволов (`sub_5B4510`);
    /// `taken` — подобралось ли что-нибудь. Узел в любом случае уходит в `thinkPatrol`.
    TakeThings {
        body: usize,
        taken: bool,
    },
    /// KDR-131 волна C: `sub_5B4490(healer, patient)` — хиллер переключил аптечку и полечил
    /// раненого союзника (`sub_5A0BB0`'s ≤1.5-ветка).
    Cure {
        body: usize,
        patient: usize,
    },
    /// KDR-131 волна C: `sub_5AE170(entity, heading, 0x87)` — доворот НАПРАВЛЕНИЯ на исходный
    /// курс (FixedTech `thinkReturn2Base`): машина возвращается к курсу расстановки, а не
    /// к клетке.
    ReturnHeading {
        body: usize,
    },
}

/// The scene, as the AI needs it. Implemented by `level::scene::GameScene`; the tests here
/// implement it on a table of numbers, which is the whole reason it is a trait.
pub trait AiWorld {
    /// `sub_5C3800`'s gate: out of combat a leaf does not think at all.
    fn in_combat(&self) -> bool;
    /// Every body of this side that is still alive, in a stable order.
    fn side_bodies(&self, side_code: i32) -> Vec<usize>;
    /// One body's world questions.
    fn sense(&self, body: usize) -> Sensed;
    /// KDR-131: every enemy this body can see RIGHT NOW -- `thinkAttack`'s visible set
    /// (`sub_5B4950`, the body's own; the group's `sub_5B4AC0` answer belongs here too, because
    /// `thinkBase` feeds the body a group report as a target). The ignore list is NOT subtracted
    /// here: [`AiSide::tick`] does that against the node's own list, the way the engine's
    /// `sub_5B7F10` runs against the node's own set.
    ///
    /// Defaulted to empty, which reads "the one target `sense` named is all there is" --
    /// [`AiSide::tick`] falls back to exactly that, so a world that overrides nothing keeps its
    /// old behaviour.
    fn visible_targets(&mut self, _body: usize) -> Vec<usize> {
        Vec::new()
    }
    /// KDR-131: can this body fire at that target right now -- the per-target half of
    /// [`Sensed::aimed_at_target`], asked again when the node's focus moves off the target
    /// `sense` was built around. Default `false` (the conservative end: the node will not fire).
    fn aimed_at(&self, _body: usize, _target: usize) -> bool {
        false
    }
    /// KDR-131: is this body turned onto that target -- the per-target half of
    /// [`Sensed::turned_onto_target`]. Default `true` so a world that does not answer never holds
    /// a turn open on the angle.
    fn turned_onto(&self, _body: usize, _target: usize) -> bool {
        true
    }
    /// Fire at the target. `false` when the shot did not happen (rejected outright).
    fn fire(&mut self, body: usize, target: usize) -> bool;

    /// KDR-131 волна D: гранатная ветка `thinkAttack` штурмовика (`5A5B10:375-381`). Шов меняет
    /// РУКИ и отвечает, пора ли бросать: `true` — граната уже в руках и гейт прошёл
    /// (`sub_5B7900` && (`sub_5B77E0(AssaultWC) == 0` || `sub_5B4310`)), бросок делает
    /// следующий [`AiWorld::fire`] (руки с гранатой ≙ активный предмет у ИИ-тела).
    /// `false` — гранат нет либо гейт не прошёл (руки возвращены штурмовому оружию —
    /// побочка-хвост `sub_5B77E0` самой ветки). Только штурмовой класс спрашивает.
    fn arm_grenade(&mut self, _body: usize, _target: usize) -> bool {
        false
    }
    /// Start walking toward the target. `false` when no step could be started.
    ///
    /// ⚠️ **Only `AssaultEnemyNode` does this.** `FixedEnemyNode::thinkAttack` (`sub_59CEB0`) has no
    /// walk-at-the-target anywhere in it -- see [`AiWorld::reposition`].
    fn approach(&mut self, body: usize, target: usize) -> bool;

    /// M12: `|F|thinkAttack: выбираем лучшую точку и идем в нее` -- pick the firing cell with
    /// `FixedHexComparator` and walk there.
    ///
    /// PROVED BY DISASSEMBLER (`sub_59CEB0`, the block guarded by `*(this+12) == 1`, i.e. the first
    /// pass of the turn):
    ///
    /// ```asm
    /// 0x0059d213  call 0x5b5450            ; the body's path entity
    /// 0x0059d21c  call 0x55c270            ; flood its pass field
    /// 0x0059d23c  lea  eax, [edi + 0x4c]   ; the node's CACHED candidate list (built once, r=10)
    /// 0x0059d244  call 0x5b54f0            ; keep the reachable ones (strict = 1)
    /// 0x0059d253  call 0x5b30f0            ; FixedHexComparator(owner, target)
    /// 0x0059d261  call 0x5b48a0            ; best = min_element(candidates, comp)
    /// 0x0059d26b  mov  [edi + 0x40], ecx   ; store the winning cell on the node
    /// 0x0059d278  mov  dword ptr [edi + 0xc], 2
    /// 0x0059d27f  call 0x5b5370            ; the body's own cell
    /// 0x0059d28c  jne  0x59d324            ; differs -> route to it and queue the walk
    /// 0x0059d353  call 0x55c2e0            ; build the route
    /// 0x0059d36a  call 0x5b81b0            ; queue the MoveActivity (0x3a7)
    /// ```
    ///
    /// When the winner IS the cell the body already stands on, the `jne` is not taken and execution
    /// falls straight through to the interrupt switch -- the turn-and-shoot half. That is why
    /// `false` here is not a failure: it means "stay put and get on with shooting".
    ///
    /// **This replaces an invention.** Until M12 the port sent a fixed body walking AT its target
    /// through [`AiWorld::approach`], which `sub_59CEB0` never does; the walk it really makes is
    /// this one, and its comparator's tie-break is "nearer to where I was standing".
    ///
    /// Defaulted to `false` so a world that drives no fixed leaves (`turn_ring`'s test double)
    /// still compiles.
    ///
    /// M12 (P1-11): `kind` is the whole behaviour difference between the leaf classes -- see
    /// [`AiSide::comparator_for`] and [`HexComparatorKind`]. It is a parameter and not a property
    /// of the body because `FixedEnemyNode` swaps its own comparator between two branches of one
    /// handler ([`LeafNode::comparator_kind`]).
    fn reposition(&mut self, _body: usize, _target: usize, _kind: HexComparatorKind) -> bool {
        false
    }
    /// M7.3: start walking AWAY from `from`. `false` when there is nowhere to run.
    fn flee(&mut self, body: usize, from: usize) -> bool;
    /// Which hex `body` stands on, so the node can tell "дошел до заданной точки" from "идем в
    /// заданную точку". `None` for a body that is not on the grid at all.
    fn body_hex(&self, body: usize) -> Option<usize>;

    /// M9: `thinkPatrol`'s "дошел до заданной точки - выбирает новую" -- draw the NEXT patrol
    /// point.
    ///
    /// The original (`sub_5A13D0`, read in full -- recon note `0x5A13D0`) builds the body's pass
    /// field through `sub_55C270` (a `PassFieldCalcer` handed to the `Drv` chain, which carries
    /// `MPLimitDrv`, so the set is bounded by the body's MOVE POINTS) and then picks a
    /// **uniformly random** element with `sub_5B54A0` -> `sub_510C20`. No comparator and no radius
    /// take part: `HexComparator` belongs to `thinkAttack`, and the `22.0` this port used to
    /// filter by is the group's ALERT range (`sub_596A40`), which has nothing to do with patrol.
    ///
    /// `None` is "мне некуда ходить!!!" -- the empty candidate set, on which the original ends the
    /// turn where the body stands.
    fn patrol_draw(&mut self, body: usize) -> Option<usize>;

    // -- M12 (P1-12): the seams `CivilianNode` needs ------------------------------------------
    //
    // All defaulted, so a world that drives no civilians at all (`turn_ring`'s test double) keeps
    // compiling. With every default in place a civilian node reads "no budget" and hands its turn
    // straight back, which is the honest answer for a world that cannot answer at all -- not a
    // civilian standing still for a reason.

    /// `sub_510C20(n)` -- a uniform integer over `[0, n - 1]`, from the level's own generator.
    fn roll_int(&mut self, _n: u32) -> u32 {
        0
    }
    /// `sub_510BE0()` -- a uniform real over `[0, 1]`.
    ///
    /// The default is `1.0` rather than `0.0` because every gate this feeds is `draw <= threshold`;
    /// a world with no generator must not be handed the lucky end of every roll.
    fn roll_real(&mut self) -> f32 {
        1.0
    }
    /// `CheckPoints` slot 3 -- the point this civilian is currently walking to, drawn if it has
    /// none yet.
    fn civilian_point(&mut self, _body: usize) -> Option<CheckPoint> {
        None
    }
    /// `CheckPoints` slot 5 -- move on to the next point. `CircleCheckPoints::operator++`
    /// (`sub_523EF0`) is a fresh draw around the body's SPAWN cell.
    fn civilian_next_point(&mut self, _body: usize) {}
    /// `sub_5AE170(body, facing, 3)` -- the turn onto a route point's own heading.
    fn civilian_turn(&mut self, _body: usize, _facing: f32) -> bool {
        false
    }
    /// `sub_5993A0`'s `(*(vtbl + 12))(character)` -- see [`CivilianWorld::range`].
    fn civilian_range(&self, _body: usize) -> i32 {
        0
    }
    /// `sub_5B23E0(sub_516680(character))` -- see [`CivilianWorld::wander_budget`].
    fn civilian_wander_budget(&self, _body: usize) -> i32 {
        0
    }
    /// `sub_597BA0` -- see [`CivilianWorld::weapon_nearby`].
    fn civilian_weapon_nearby(&self, _body: usize) -> bool {
        false
    }
    /// `sub_516A10(character, 1)` with a non-empty stack.
    fn civilian_loaded_weapon(&self, _body: usize) -> bool {
        false
    }
    /// `sub_516A10(character, 1)` alone -- see [`CivilianWorld::has_weapon`].
    fn civilian_has_weapon(&self, _body: usize) -> bool {
        false
    }
    /// `sub_599EA0`'s own-container reload -- see [`CivilianWorld::reload`].
    fn civilian_reload(&mut self, _body: usize) -> bool {
        false
    }
    /// `sub_545F70(entity->graphHuman(), 1 | 2)` -- see [`CivilianWorld::set_gait`].
    ///
    /// The world's own `set_gait` seam, and NOT a new mechanism: a level implements it with the
    /// same call its posture buttons make, so a frightened civilian is priced and animated exactly
    /// like a player body that was told to run.
    fn civilian_set_gait(&mut self, _body: usize, _gait: Gait) {}
    /// The body scan of `sub_598550`.
    fn civilian_hostile(&self, _body: usize, _factions: u32) -> Option<usize> {
        None
    }
    /// `my position - his position`.
    fn civilian_away_from(&self, _body: usize, _target: usize) -> Option<[f32; 3]> {
        None
    }
    /// `sub_5993A0`'s projection of `range * direction` off this body's own cell.
    fn civilian_flee_cell(&self, _body: usize, _away: [f32; 3], _range: i32) -> Option<usize> {
        None
    }
    /// The same test for the fallback's `(dx, dy)` offset from the current cell.
    fn civilian_cell_offset(&self, _body: usize, _dx: i32, _dy: i32) -> Option<usize> {
        None
    }
    /// `sub_5B59A0` -- the nearest object of type `7`.
    fn civilian_interest_cell(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// KDR-131 волна D: охота state `9` мирного — первый достижимый лежащий ствол В РУКИ
    /// (`sub_599EA0`, else-ветка). `false` — оружия в пределах досягаемости нет.
    fn civilian_take_ground_weapon(&mut self, _body: usize) -> bool {
        false
    }
    /// The observer event `5` of `sub_59AD60`, taken and cleared.
    ///
    /// The engine delivers it the instant the damage lands; this port parks it on the body and
    /// hands it over on the civilian side's next frame, because the node itself lives on
    /// [`AiSide`] and the side only runs on its own turn. A civilian cannot act between the two
    /// moments anyway.
    fn take_civilian_hit(&mut self, _body: usize) -> Option<CivilianAttacker> {
        None
    }

    // -- M12 (P1-14): the seams the BOT classes need ---------------------------------------------
    //
    // Defaulted for the same reason the civilian ones are: a world that drives no bots at all
    // (`turn_ring`'s test double) keeps compiling, and with every default in place a bot sees
    // nobody and can reach nowhere, which ends its turn where it stands.

    /// `sub_5B4CB0(myId, &out, 256)` / `sub_5B4E00(..., zone)` -- see
    /// [`super::ai_bot::BotWorld::visible_targets`], including why the mask is not reproduced.
    fn bot_visible_targets(&mut self, _body: usize, _zone: Option<BotZone>) -> Vec<usize> {
        Vec::new()
    }
    /// `sub_55C270(entity, 0, &out, 4)`, intersected with the zone when there is one.
    fn bot_reachable_cells(&mut self, _body: usize, _zone: Option<BotZone>) -> Vec<usize> {
        Vec::new()
    }
    /// `sub_5B5CF0(me, target)`.
    fn bot_can_see(&self, _body: usize, _target: usize) -> bool {
        false
    }
    /// `sub_5B5C70(target, zone)`.
    fn bot_target_in_zone(&self, _body: usize, _target: usize, _zone: BotZone) -> bool {
        false
    }
    /// `sub_55CC20(target)` + `sub_55CAA0(target)` -- the free cell beside the target the wave
    /// recorded when it bumped into it (KDR-51: [`crate::logic::path::PassField`]'s own blocker
    /// table), `None` for the engine's «к цели нельзя подойти» (`0x6956B0`).
    fn bot_approach_cell(&mut self, _body: usize, _target: usize) -> Option<usize> {
        None
    }
    /// `sub_5B71F0(myId, &(mine + (1, 1, 1)), ...)` -- the repair bot's shot into the air.
    fn bot_repair_shot(&mut self, _body: usize) -> bool {
        false
    }
    /// The `t_bot`'s home cell -- `sub_598390`'s `this + 32`, the centre of its zone.
    ///
    /// Read from the world rather than kept on the node because the engine reads it out of the
    /// SAVE STREAM, and this port has no such stream: the placement's own cell at the moment the
    /// node is built is the same information.
    fn bot_home_cell(&self, _body: usize) -> Option<usize> {
        None
    }

    // -- M12 (P1-14): the seams the BUS needs -----------------------------------------------------
    //
    // All three route slots default to "no route", which is what this port actually has -- see
    // `super::ai_bus`'s own caveat.

    /// Route slot 3.
    fn bus_cell_kind(&self, _body: usize, _cell: usize) -> RouteCell {
        RouteCell::Plain
    }
    /// Route slot 4.
    fn bus_entry_cell(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// Route slot 5.
    fn bus_next_leg(&mut self, _body: usize, _from: usize) -> Option<Vec<usize>> {
        None
    }
    /// `sub_5977D0`.
    fn bus_lane_clear(&mut self, _body: usize) -> bool {
        false
    }
    /// `sub_515A60(data, 1)`.
    fn bus_mark(&mut self, _body: usize) {}
    /// `sub_597C10`.
    fn bus_take_off_map(&mut self, _body: usize) {}
    /// `sub_598770` in full.
    fn bus_drop_passengers(&mut self, _body: usize) -> bool {
        false
    }
    /// `sub_547930` + `sub_554FE0`/`sub_555150` + `sub_55CD10`.
    fn bus_put_on_map(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// `sub_5AD870(bus, &path, 0x42)`.
    fn bus_drive(&mut self, _body: usize, _path: &[usize]) -> bool {
        false
    }

    // -- M12 (P1-14): the one seam the ALARMIST needs ---------------------------------------------

    /// `*(byte)(entity->slot5() + 36) = 1` -- force this body's panic selector to `shock` without
    /// rolling. See [`super::ai_civil`]: this is `panic.txt`'s first branch, and the alarmist node
    /// is its writer.
    fn force_shock(&mut self, _body: usize) {}

    /// ⭐ KDR-35: `sub_5AD060`'s own first half -- evaluate the body's panic selector (morale
    /// against `panic.txt`, the `+36` flag consumed first) and return the state the singleton
    /// parks. Called ONLY at a node's turn start, by [`AiSide::panic_gate`] with `assign`.
    ///
    /// `None` is "no such body / no panic table" and reads as `Normal`, which keeps every test
    /// world that does not model panic on its old behaviour.
    fn refresh_panic(&mut self, _body: usize) -> Option<super::panic::PanicState> {
        None
    }

    /// `sub_5AD010`'s own question: is the panic reaction of the body the singleton drives still
    /// playing?
    ///
    /// Answered `false` by every world in this port -- see [`super::panic::PanicPlayer`] for why
    /// (there is no panic reaction ACTIVITY here; `Mood` resolves the same three states in one
    /// frame). Kept as a seam so a future reaction subsystem has one place to answer from.
    fn panic_reaction_playing(&self, _body: usize) -> bool {
        false
    }

    /// M9: `thinkPatrol`'s "идем в заданную точку" -- route to the stored point and queue the walk.
    ///
    /// `false` is the original's empty-route case, on which it resets the stored point to where the
    /// body stands rather than ending the turn.
    fn patrol_walk(&mut self, body: usize, target: usize) -> bool;

    /// KDR-131: the cell of an item this body's node wants (`thinkBase`'s `sub_5B8840(this+64)`
    /// arm). `None` until a world feeds item cells to the tree -- the same honesty as
    /// [`AiWorld::civilian_weapon_nearby`].
    fn kit_site(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// KDR-131 волна A: `sub_5B64B0` -- "мы подошли к аптечке - возьмем, если сможем". `false` when the
    /// pickup did not happen; either way the node moves on to `Return2Base`, as the helper does.
    fn take_kit(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// KDR-131 волна B1: `sub_5B85B0` — самолечение раненого узла активной аптечкой
    /// (`sub_5B5100` ранен? → `sub_5B5B70` запас? → `sub_5B79E0` аптечку в руки →
    /// `sub_5B4490(healer, healer)`). НЕ таймер регенерации (`A[19]`, `sub_530710`).
    /// Движок зовёт его в самом верху `thinkBase`/`thinkPatrol`/`thinkWeaponSearch`;
    /// здесь — те же места, действие кадра не занимает (лечение мгновенно).
    fn self_heal(&mut self, _body: usize) -> bool {
        false
    }
    /// KDR-131 волна A: спавн-клетка тела — `thinkReturn2Base`'s home (`+44/+48` узла,
    /// записанный конструктором класса из клетки старта; у порта это
    /// `PopulationPlacement::spawn_hex`). `None` = «дома нет», и состояние честно отвечает
    /// «доигран» вместо вечной ходьбы в никуда.
    fn spawn_hex(&self, _body: usize) -> Option<usize> {
        None
    }
    /// KDR-131 волна A: `sub_5B59A0(body, &cell)` — «предмет рядом»: клетка ближайшего
    /// лежащего на земле предмета классов 1|2|4 (оружие/патроны/граната), БЕЗ ограничения
    /// радиуса — тело идёт к нему, пока хватает очков хода. Питает `weapon_site_known`
    /// состояний `WeaponSearch`/`WeaponTake`; `None` — мир ничего не отвечает, и безоружное
    /// тело доигрывает ход там, где стоит (прежнее поведение).
    fn weapon_site(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// KDR-131 волна A: `sub_5B8460(&cell, &comparator)` — хвост `thinkWeaponTake` НА КЛЕТКЕ:
    /// подбор в радиусе 1.5 (`sub_5B6320`), граната/экипировка компаратором (`sub_5B7900`/
    /// `sub_5B77E0`), догоняющий подбор с земли (`sub_5B67D0`) и нормализация ≤2 стволов
    /// (`sub_5B4510`). `false` — тело ещё не на клетке; `true` — прибытие состоялось, узел
    /// уходит к `Return2Base` (у штурмового класса — в `thinkFixed`) независимо от того,
    /// нашлось ли само оружие: тело функции всегда пишет `*(this+12) = 2` и отвечает 1.
    fn take_weapon_at(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// KDR-131 волна A: `sub_5A5730`'s центр — выбрать клетку обстрела: резерв очков хода
    /// под выстрел/полный поворот (лестница режимов `sub_5B55B0` {0→2→1},
    /// [`crate::logic::ai_node::walk_candidate_radius`]), диск вокруг СЕБЯ этим радиусом
    /// (`sub_5B47D0`), достижимые (`sub_5B54F0`), лучший компаратором AssaultHex/
    /// PatrolHex/... (`sub_5B48A0`). Возвращает ПОБЕДИТЕЛЯ — узел сам пишет его в пару
    /// chase-полей `+72/+76`; `None` — резерв исчерпан или диск пуст («0» оригинала).
    /// Ходьба к победителю — вызывающий (`AiSide::attack_chain`), тем же `sub_5B81B0(0x3A7)`.
    fn firing_cell(&mut self, _body: usize, _target: usize) -> Option<usize> {
        None
    }
    /// M8.3: turn `body` on the spot to face `target` -- the `RotateActivity` `thinkAttack` queues
    /// in place of a shot when the angle test fails. `false` when no turn can be started.
    fn turn_toward(&mut self, body: usize, target: usize) -> bool;
    /// M8.5: turn `body` through one LEG of the look-round sweep -- the `RotateActivity`
    /// `thinkLookRound` queues (`sub_59E110`, mask `0x187`).
    ///
    /// `leg` is the node's own counter (`+0x14`), and the three legs are the engine's own:
    /// `0` = the body's facing plus `SWEEP_FIRST_LEG` (2pi/3), `1` = its REMEMBERED starting facing
    /// plus `SWEEP_SECOND_LEG` (4pi/3), `2` = back to that remembered facing. The origin is
    /// remembered on leg `0` -- adding to the live facing on every leg would drift.
    ///
    /// `false` when no turn can be started, which the caller treats as "this body has nothing left
    /// to do this turn" rather than leaving it holding the turn forever.
    fn sweep_turn(&mut self, body: usize, leg: u32) -> bool;

    // -- M11: the three seams `AssaultEnemyNode` needs and `FixedEnemyNode` does not ------------
    //
    // Defaulted so that a world which drives only fixed leaves (`turn_ring`'s own test double)
    // keeps compiling. `level::scene::GameScene` overrides all three, which is what puts the
    // assault node in front of a player's eyes rather than in front of a test's.

    /// M11: `sub_596A40(group, self, 0, &target, 22.0)` -- tell every ALLY within `22.0` units that
    /// this body has spotted `target`.
    ///
    /// PROVED BY DISASSEMBLER for the radius: `0x5a67da  movss xmm0, [0x697c3c]`, and `0x697c3c`
    /// holds `00 00 b0 41` = `22.0f`. `sub_596A40` walks the group's node list, skips the caller,
    /// and calls vtable slot `+36` (slot 9, `sub_5A5460` for an assault node) on everyone inside the
    /// radius -- which is what raises [`Sensed::enemy_reported`] on them.
    ///
    /// Called by `thinkFixed`, `thinkLookRound` and `thinkPursuit` at the moment each prints
    /// "я увидел врага!".
    fn alert_allies(&mut self, _body: usize, _target: usize, _range: f32) {}

    /// M11: the tail of `sub_5A5230`/`sub_5A5000` -- take the cell to chase and CLEAR the flag that
    /// offered it, so the same shot cannot start the same chase twice.
    ///
    /// `which` says which flag is being consumed, because the two are separate fields (`+68` and
    /// `+48`) with separate cells (`+60/+64` and `+52/+56`).
    fn take_pursuit_trigger(&mut self, _body: usize, _which: PursuitTrigger) -> Option<usize> {
        None
    }

    /// M11: `sub_5A44A0`'s own gate, applied where this port can see the node's state.
    ///
    /// The engine refuses to RAISE the shot-at flag while the node sits in state `2`, `3` or `4`
    /// (`0x5a44b7 cmp eax, 2 / 0x5a44bc cmp eax, 4 / jle`). This port raises the flag on the body
    /// when damage lands, because that is the only place it knows the geometry, and drops it here
    /// on the frames where the engine would never have raised it.
    fn forget_being_shot_at(&mut self, _body: usize) {}

    /// KDR-131 хвост (2026-09-21): событие 3 шины группового менеджера (`sub_52B9D0`) —
    /// «тело умерло», payload `{жертва, убийца, 0}` (`sub_518BC0`). Подписаны РОВНО Patrol
    /// и Assault (конструкторы `59F2A0`/`5A35C0` регистрируют слушателей с кодами 6 и 3;
    /// Fixed — только 6); обработчики: `59FA50` (Patrol: жертва == цель `+44` → снять,
    /// жертва == пациент `+56` → снять) и `5A4650` (Assault: жертва == репортёр доклада
    /// `+48` → снять доклад целиком). У порта из этих полей живы пациент патруля (на узле)
    /// и репортёр доклада (на теле), поэтому два вопроса:
    ///
    /// * [`Self::body_gone`] — «эта сущность уже выбыла?»; узел снимает поле сам;
    /// * [`Self::forget_dead_report`] — сцена снимает доклад с мёртвым репортёром.
    ///
    /// Доставка опросом в кадре тика, а не пушем по шине: поле очищается в том же кадре,
    /// где смерть стала видна, — наблюдаемый результат совпадает (порт-решение).
    fn body_gone(&self, _body: usize, _other: usize) -> bool {
        false
    }
    /// KDR-131 хвост: см. [`Self::body_gone`] — assault-половина события 3 (`5A4650`):
    /// репортёр `+48` умер → его доклад снят (`+48 = 0`, заодно и его клетка).
    fn forget_dead_report(&mut self, _body: usize) {}

    /// ⭐ KDR-113: take ONE walk-interrupt sighting of `body`'s -- the engine's `OpponentViewDrv`
    /// half of the per-hex walk chain (`sub_5C0F20`: for each newly seen hostile,
    /// `sub_5AEB10(5, &enemy)` -- interrupt code 5 -- and the activity is closed; see
    /// [`crate::logic::activity::Interrupt`]). `Some(enemy)` is the sighting, consumed so the same
    /// one cannot re-take the turn twice; the REACTION half (code 4, `sub_5C0030` -> `sub_5BFE50`)
    /// is a separate subsystem the port does not have.
    ///
    /// Defaulted to `None` for worlds that never stop a walk on a sighting.
    fn take_walk_interrupt(&mut self, _body: usize) -> Option<usize> {
        None
    }

    /// F1.1/F1.3 (G3): ЧЬЁ тело сейчас играет активностью — `MoveActivity`/`RotateActivity`/
    /// `ShootActivity` сидят в слоте `+0x10` КОНКРЕТНОГО узла (`sub_5B8750` читает его, а не
    /// «какую-то активность мира»). Потребители:
    ///
    /// * завершение курсорного ребёнка и его догоняющий каскад ([`Self::tick`]): тело,
    ///   чья активность ещё играет, курсор не отпускает — как у движка, где ходящий
    ///   ребёнок и остаётся курсорным;
    /// * `Sensed::previous_action_busy` у настоящего мира: `owner == Some(body)`
    ///   ([`crate::level::scene::GameScene::activity_owner`]).
    ///
    /// Умолчание `None` — «ничего не играет»: миры без активностей (тестовые фейки) не
    /// держат ход никогда.
    fn activity_owner(&self) -> Option<usize> {
        None
    }

    /// F2.1 (G5): забрать ОДНО событие «кончились мувпоинты» тела — код `7`,
    /// `5AD6D0(this+8, 7)` (тот же подписочный механизм, что у кода `5` в
    /// [`Self::take_walk_interrupt`]). ПИСАТЕЛЬ — мир: движение, доигравшее на последнем
    /// очке, сообщает об этом каналом (завершение хода — событие активности, а не вывод из
    /// [`Sensed::can_act`]); узлы подписаны и разбирают код в `thinkAttack`'овском свитче
    /// (ветка `7`: `phase = 3`, ход сдан на месте). `true` — событие было и ПОГАШЕНО:
    /// одно движение — одно событие.
    ///
    /// Умолчание `false` — мир, у которого движения не кончаются (тестовые фейки без
    /// ходьбы). См. также [`Inputs`]'s interrupt doc: вывод «can_act == false ⇒ код 7»
    /// снят — хвост `sub_5B8160` и событие 7 теперь различаются.
    fn take_move_points_interrupt(&mut self, _body: usize) -> bool {
        false
    }

    /// KDR-131 волна C: хвост `sub_5A2330` НА ТОЧКЕ СБОРА — тройня подбора в радиусе 1.5
    /// (патроны `sub_5B6320`, аптечки `sub_5B64B0`, ствол/граната `sub_5B6640`, каждый с
    /// ценой MP) и нормализация ≤2 стволов (`sub_5B4510`, лишние на землю). `false` —
    /// ничего не подобралось; узел в любом случае уходит в `thinkPatrol`.
    fn take_things_at(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// KDR-131 волна C: `sub_5B4490(healer, patient)` в полном обрамлении `sub_5A0BB0`'s
    /// ≤1.5-ветки: `sub_5B79E0` (аптечку в руки), лечение, `sub_5B7900`/`sub_5B77E0`
    /// (вернуться к оружию). `false` — лечение не состоялось.
    fn cure_ally(&mut self, _body: usize, _patient: usize) -> bool {
        false
    }
    /// KDR-131 волна C: планарная дистанция между телами — `sub_5B59FAD0`, вопрос
    /// «пациент в досягаемости 1.5?». `None` читается «в досягаемости»: мир, который не
    /// отвечает, завершает машину вместо вечной ходьбы к пациенту.
    fn bodies_distance(&self, _a: usize, _b: usize) -> Option<f32> {
        None
    }
    /// KDR-131 волна C: курс расстановки тела (`sub_5A8910`'s `+40`, у порта —
    /// [`crate::level::PopulationPlacement::spawn_facing_degrees`]), в радианах.
    /// `None` — «домашнего курса нет»: узел честно доигрывает ход.
    fn spawn_facing(&self, _body: usize) -> Option<f32> {
        None
    }
    /// KDR-131 волна C: `sub_5AE170(entity, heading, 0x87)` — доворот на заданный курс
    /// (маска AIM `0x87`, биллинг по `sub_527830`). `false` — поворот не состоялся.
    fn turn_to_heading(&mut self, _body: usize, _heading: f32) -> bool {
        false
    }
    /// KDR-147/D6: «встать» — `sub_5B6D80`, да-ветка `sub_5B60F0` в `Fixed::thinkAttack` после
    /// исчерпания ignore-набора (аудит §2.1). Тело должно сменить стойку на стоячую
    /// (`GraphHuman+48` из `1` наружу); `false` — мир не смог (нет тела/таблиц, отказ цены),
    /// и кадр тогда рапортует [`Act::GaveUp`], а не крутится на месте.
    ///
    /// Defaulted to `false`: мир, который не умеет менять стойку, честно отказывает, и сидячее
    /// тело доигрывает ход там, где стоит.
    fn stand_up(&mut self, _body: usize) -> bool {
        false
    }

    /// KDR-131 хвост (2026-09-21): «сесть» — `sub_5B6D30`, гейт-обёртка над `sub_545FC0(…, 1)`:
    /// действие только если тело ещё НЕ сидит (`GraphHuman+48 != 1`), иначе no-op без цены.
    /// Два места вызова у движка, оба в `Fixed::thinkAttack` (`sub_59CEB0`): сесть перед
    /// выстрелом (после пройденной проверки угла, перед `sub_5B6CA0`) и в не-да ветке
    /// `sub_5B60F0` («игнор-набор исчерпан, не сидит») — там же `phase = 3`. Отказ мира
    /// (`527F40`: MP меньше цены смены стойки) выстрелу НЕ мешает — возвращаемое значение
    /// у движка игнорируется, так и здесь.
    fn sit_down(&mut self, _body: usize) -> bool {
        false
    }

    /// KDR-131 хвост: осанка штурмовика по ЗДОРОВЬЮ — `sub_5A5B10`, `[ДИЗ 0x5A627F]`:
    /// `comiss 0.6` против результата `sub_510BE0` (доля здоровья 0..1), **не RNG-ролл** —
    /// спека волны E3 читала его как «ролл 0.6», дизасм опроверг. Здоров (`>= 0.6`) →
    /// `sub_5B6D80` (встать, если сидит), ранен → `sub_5B6D30` (сесть, если стоит); уже в
    /// нужной стойке — no-op. Штурмовик делает это на каждом проходе `thinkAttack`, который
    /// дошёл до решения «стрелять/бросать», — у порта один вопрос в `attack_chain`, перед
    /// гранатной веткой. `false` — мир не смог (нет тела, отказ цены `7 MP`); как у
    /// [`Self::sit_down`], отказ решением не мешает.
    fn stance_by_health(&mut self, _body: usize) -> bool {
        false
    }
}

/// What one frame of a computer side produced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideTick {
    /// The side has played out -- the flag `turn_ring` writes into its `done`. F1.2: истина —
    /// курсор: `cursor == order.len()`, либо бюджет.
    pub done: bool,
    /// The progress-bar quotient (`sub_557040`'s, over the tree's own weight). F2.2 (G4):
    /// числитель = [`AiSide::completed_weight`] (`this+12`) + доля курсорного ребёнка,
    /// знаменатель = число детей ([`AiSide::order`]); reep уменьшает знаменатель —
    /// «остановленный ребёнок исчезает из slot4». `0.0` для стороны без детей.
    pub fraction: f32,
    /// The one action performed this frame, if any.
    pub acted: Option<Act>,
    /// The turn was ended by [`MAX_FRAMES_PER_TURN`] rather than by the bodies playing out.
    pub exhausted: bool,
    /// M8.3: how many bodies were still holding the turn at the END of this frame.
    ///
    /// Exists because the budget's own message says "this is a bug" without saying whose: a live
    /// run stalled a side of 21 after eleven of them had walked, and nothing in the log named the
    /// ones that never finished.
    pub holding: usize,
    /// M7.6 diagnostics, counted over the bodies ticked THIS frame (a body that has already played
    /// out is not asked again). Exists because a live run showed a side of 21 firing twice, and
    /// nothing in the log said whether the other 19 saw nobody, could not shoot, or were broken.
    pub census: Census,
}

/// Why a side's bodies did or did not act, counted for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Census {
    /// Bodies still holding the turn at the start of this frame.
    pub asked: usize,
    /// ...of which found a target at all.
    pub with_target: usize,
    /// ...of which could fire at it right now.
    pub could_fire: usize,
    /// ...of which held no usable weapon.
    pub unarmed: usize,
    /// ...of which were out of move points.
    pub spent_points: usize,
}

/// M11: which leaf CLASS a body got, with its state inside.
///
/// The two are different classes in the original -- different vtables, different dispatchers,
/// different state counts, numbers that do not line up -- so this port keeps them as different
/// types rather than one machine with a mode flag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Node {
    /// `FixedEnemyNode` (`sub_59CCE0`), and its `patrols`/`tech` variants.
    Fixed(LeafNode),
    /// `AssaultEnemyNode` (`sub_5A4560`).
    Assault(AssaultNode),
    /// M12 (P1-12): `CivilianNode` (`sub_59A760`) -- eleven states, its own observer, and no
    /// relation to either combat class. See [`CivilianNode`].
    Civilian(CivilianNode),
    /// M12 (P1-14): one of the three bot classes -- `sub_59A520` / `sub_59AC10` / `sub_59AAE0`.
    Bot(BotNode),
    /// M12 (P1-14): `BusNode` (`sub_59A660`).
    Bus(BusNode),
    /// M12 (P1-14): `AlarmistNode` (`sub_59C6C0`).
    Alarmist(AlarmistNode),
    /// KDR-131 волна C: `PatrolEnemyNode` (`sub_59F910`, vtable `0x6960B8`).
    Patrol(PatrolNode),
}

impl Node {
    /// This node's state, whichever class it is -- for a log line or a test.
    #[must_use]
    pub fn state(self) -> NodeState {
        match self {
            Self::Fixed(node) => NodeState::Fixed(node.state()),
            Self::Assault(node) => NodeState::Assault(node.state()),
            Self::Patrol(node) => NodeState::Patrol(node.state()),
            Self::Civilian(node) => NodeState::Civilian(node.state()),
            Self::Bot(node) => NodeState::Bot(node.state()),
            Self::Bus(node) => NodeState::Bus(node.state()),
            Self::Alarmist(_) => NodeState::Alarmist,
        }
    }

    /// `sub_5A4B90`, vtable slot 8 of BOTH classes -- switch the node off (state `6`).
    ///
    /// See [`super::ai_node::State::Stopped`]: the value is written from outside the machine, never
    /// by a handler, so it is a method on the node and a call in [`AiSide::tick`].
    pub fn stop(&mut self) {
        match self {
            Self::Fixed(node) => node.stop(),
            Self::Assault(node) => node.stop(),
            // KDR-131 волна C: у патруля СВОИ слоты стопа (`sub_59FAC0` пишет 7 — шестёрка
            // занята thinkPursuit), механика та же.
            Self::Patrol(node) => node.stop(),
            // ...and `CivilianNode`'s own slot 8 (`sub_59ADE0`) writes `11`, a value its own
            // dispatcher has no case for. See [`CivilianState::Finished`].
            Self::Civilian(node) => node.stop(),
            // ⚠️ **None of the three new classes has a slot 8 at all** -- their vtables carry the
            // base `AINode` entry, and nothing in `sub_59A520`/`sub_59A660`/`sub_59C6C0` reads an
            // "off" value. So a bot, a bus or an alarmist that leaves the side is simply not ticked
            // again (`side_bodies` no longer lists it); there is no state to write and inventing
            // one would give them a stop the engine does not give them.
            Self::Bot(_) | Self::Bus(_) | Self::Alarmist(_) => {}
        }
    }

    /// `sub_59CE60`, vtable slot 7 of both classes -- "is this node switched off AND idle?".
    #[must_use]
    pub fn is_stopped(self, action_busy: bool) -> bool {
        match self {
            Self::Fixed(node) => node.is_stopped(action_busy),
            Self::Assault(node) => node.is_stopped(action_busy),
            Self::Patrol(node) => node.is_stopped(action_busy),
            Self::Civilian(node) => node.is_stopped(action_busy),
            // See `stop`: no such slot on these three, so they are never "switched off".
            Self::Bot(_) | Self::Bus(_) | Self::Alarmist(_) => false,
        }
    }

    /// F1.3 (G1): `sub_5B8750(this, NULL)` — тик БЕЗ указателя `done`: пре-гейт сбрасывает
    /// фазу диспетчера в начало ([`crate::logic::activity::TurnPhase::Clear`], значение `0`)
    /// и выходит, не запуская автомат. Так движок обслуживает НЕкурсорных детей каждый кадр
    /// (`sub_5969D0`: `if (child != курсор) slot2(child, NULL)`).
    pub fn tick_null(&mut self) {
        match self {
            Self::Fixed(node) => node.tick_null(),
            Self::Assault(node) => node.tick_null(),
            Self::Patrol(node) => node.tick_null(),
            // ⚠️ Мирные и боты — no-op, и это чтение их диспетчеров, а не пробел: у
            // `CivilianNode`/`IndifferentNode`/`FixedNPCNode`/`BusNode` и трёх ботов
            // пре-гейта `sub_5B8750` в диспетчерах нет (их тики не начинаются с него),
            // и NULL-вызов им фазу не сбрасывает. Собственный сброс фазы ботов —
            // `BotNode::begin_turn`, который зовёт [`Self::begin_turn`].
            Self::Civilian(_) | Self::Bot(_) | Self::Bus(_) | Self::Alarmist(_) => {}
        }
    }
}

/// M11: a state of either class, so one log line can name both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Fixed(State),
    Assault(AssaultState),
    /// KDR-131 волна C: see [`PatrolState`].
    Patrol(PatrolState),
    /// M12 (P1-12): see [`CivilianState`].
    Civilian(CivilianState),
    /// M12 (P1-14): see [`BotState`].
    Bot(BotState),
    /// M12 (P1-14): see [`BusState`].
    Bus(BusState),
    /// M12 (P1-14): `AlarmistNode` has no state field at all -- see [`super::ai_civil`].
    Alarmist,
}

/// One computer side's turn: a leaf per body, plus who has already played out.
///
/// KDR-131 волна F1.2: это [`AiSide`]'s own reading of the engine's **`CompoundNode`**
/// (`sub_596870`) — список детей `this+1`, курсор `this+2`, накопитель веса `this+12`.
/// Каждую сторону обходит ровно ОДИН курсорный ребёнок; остальные обслуживаются
/// ([`Self::service`], `sub_5969D0`). Подкоманды (`SubteamNode`) не воспроизводимы — см.
/// модульную доку; архитектура готова к рекурсивному обобщению.
#[derive(Debug, Clone, Default)]
pub struct AiSide {
    side: i32,
    nodes: BTreeMap<usize, Node>,
    spent: BTreeSet<usize>,
    frames: u32,
    /// F1.2 (G2): порядок первого появления тел — `CompoundNode`'s child list `this+1`.
    /// Порядок ВСТАВКИ (как тело впервые попал в `side_bodies`, ≙ порядок спавна), не
    /// порядок номеров: переиспользованный номер встаёт в конец списка, как новый ребёнок.
    /// Держится под [`Self::service`]: покинувшие сторону тела вычёркиваются с фиксапом
    /// курсора.
    order: Vec<usize>,
    /// F1.2 (G2): курсор `this+2` — индекс в [`Self::order`] текущего ребёнка.
    /// `cursor == order.len()` ≙ «курсор == хвост» — ход стороны доигран
    /// (`sub_596870`: `*done = 1`). Сбрасывается в 0 в [`Self::begin_turn`].
    cursor: usize,
    /// F1.2/F2.2 (G4): накопитель веса завершённых детей — `this+12`. Ребёнок приносит
    /// свой вес (`slot4` листа = 1.0, `sub_59AE10`) в момент, когда курсор его проходит;
    /// знаменатель полосы — [`Self::order`].len() (`sub_557040`'s quotient).
    completed_weight: f32,
    /// M12: bodies whose fixed leaf has already chosen its firing cell THIS TURN.
    ///
    /// The engine gates the whole choose-a-cell block on `*(this+12) == 1`, its phase field, which
    /// is `1` only on the first pass of a turn: the block itself writes `2` there
    /// (`0x0059d278 mov dword ptr [edi + 0xc], 2`). The only writers that put it back to `1` are
    /// the interrupt codes `4`/`5` ("сработала реакция или увидел нового врага") -- and since
    /// KDR-113 the SIGHTING code 5 is delivered (`new_enemy_interrupts`), so this set is cleared
    /// at that delivery: a retaken turn may choose its firing cell again. Code 4 (the reaction
    /// shot, `sub_5C0030` -> `sub_5BFE50`) still has no writer in this port.
    repositioned: BTreeSet<usize>,
    /// KDR-131 волна D: кому `IndifferentNode` (`sub_59AA50`) уже отдался в этом ходу.
    /// Фаза диспетчера сбрасывается его `a2 == nullptr`-вызовом (`AiSide::begin_turn`), и
    /// `sub_5AD060` (здесь — [`AiSide::panic_gate`] с `assign`) звучит РАЗ В ХОД, не раз в кадр.
    indifferent_gated: BTreeSet<usize>,
    /// ⭐ KDR-113: bodies whose walk was stopped by a SIGHTING (`OpponentViewDrv`, interrupt
    /// code 5) and whose turn has not been retaken yet. Mirrors the engine's interrupt field
    /// `+9`/`+36`: it PERSISTS until the node's own `thinkAttack` consumes it -- `AiSide::tick`
    /// delivers it on the node's first tick at the Attack state and clears it there, exactly where
    /// the handlers clear `*(this+9)` -- surviving a turn boundary the same way the engine's field
    /// does.
    ///
    /// The writer is [`AiWorld::take_walk_interrupt`]; the REACTION code 4 has no writer in this
    /// port (its subsystem does not exist), so this carries only the sighting.
    new_enemy_interrupts: BTreeSet<usize>,
    /// F2.1 (G5): события «кончились мувпоинты» (код `7`), принятые от мира, но ещё не
    /// доставленные в машину узла — порт-эквивалент поля `+0x24` узла. Принимаются в
    /// [`Self::service`] для КАЖДОГО тела (движение могло доиграть на последнем очке, пока
    /// его владелец ждал завершения курсора), доставляются курсорному телу в кадре.
    /// Чистятся в [`Self::begin_turn`]: новый ход = очки восстановлены, устаревший «нет
    /// очков» смысла не имеет.
    move_points_events: BTreeSet<usize>,
    /// ⭐ KDR-113: тела, чей выстрел этот ход уже ОТКАЗАЛ мир (`AiWorld::fire` == false при
    /// пройденном [`Sensed::aimed_at_target`]). У оригинала после доворота фабрика
    /// `sub_5B71A0` отказывает только по цене/патронам — и повторная попытка в том же ходу
    /// тем же исходом; держать кадр до бюджета сторожа — порт-изобретение. Второй отказ
    /// [`AiSide::attack_chain`] сдаёт ход ([`Act::GaveUp`]); подход после ПЕРВОГО отказа
    /// («подойдем поближе») работает как прежде. Чистится в [`Self::begin_turn`].
    fire_refused: BTreeSet<usize>,
    /// M12 (P1-14): `PanicPlayerDetails::PanicPlayerImp` -- the gate every peaceful node opens its
    /// turn with (`sub_5AD060` / `sub_5AD010`).
    ///
    /// One object in the original, for the whole game. One per side here, which is a difference
    /// with no behavioural weight while [`AiWorld::panic_reaction_playing`] answers `false`: the
    /// singleton is assigned and released inside a single frame, so two sides can never contend for
    /// it. Said out loud because it WOULD matter the moment a reaction can span frames.
    panic_player: PanicPlayer,
}

impl AiSide {
    #[must_use]
    pub fn new(side: i32) -> Self {
        Self {
            side,
            nodes: BTreeMap::new(),
            spent: BTreeSet::new(),
            frames: 0,
            order: Vec::new(),
            cursor: 0,
            completed_weight: 0.0,
            repositioned: BTreeSet::new(),
            indifferent_gated: BTreeSet::new(),
            new_enemy_interrupts: BTreeSet::new(),
            move_points_events: BTreeSet::new(),
            fire_refused: BTreeSet::new(),
            panic_player: PanicPlayer::new(),
        }
    }

    #[must_use]
    pub fn side(&self) -> i32 {
        self.side
    }

    /// The state one body's FIXED leaf is parked in, for a log line or a test. `None` for a body
    /// with no node at all AND for one driven by an assault node -- see
    /// [`Self::assault_state_of`].
    #[must_use]
    pub fn state_of(&self, body: usize) -> Option<State> {
        match self.nodes.get(&body) {
            Some(Node::Fixed(node)) => Some(node.state()),
            _ => None,
        }
    }

    /// M11: the state one body's ASSAULT leaf is parked in. `None` for a fixed leaf, which is what
    /// lets a test assert that a body is on the assault machine and not merely in a same-named
    /// state of the wrong one.
    #[must_use]
    pub fn assault_state_of(&self, body: usize) -> Option<AssaultState> {
        match self.nodes.get(&body) {
            Some(Node::Assault(node)) => Some(node.state()),
            _ => None,
        }
    }

    /// M11: the whole node, class included.
    #[must_use]
    pub fn node_of(&self, body: usize) -> Option<Node> {
        self.nodes.get(&body).copied()
    }

    /// ⭐ **`R4a2b`: тело с этим номером УНИЧТОЖЕНО — вся память о нём стирается.**
    ///
    /// `[ДИЗ 0x51F5C2..0x51F5CD]` удаление из реестра обнуляет слот и тут же зовёт удаляющий
    /// деструктор: `mov dword [eax+edx*4], 0` / `mov eax,[ecx]; push 1; call [eax]`. То есть у
    /// оригинала сущности после этого нет вовсе, и всё, что на неё ссылалось, ссылается на
    /// покойника; у самого дерева поведения лист привязан к сущности, а не к числу.
    ///
    /// `[ДИЗ 0x516EB7..0x516ECC]` а вот номер живёт дальше: добавление отдаёт ПЕРВЫЙ СВОБОДНЫЙ
    /// слот начиная с единицы, так что освободившийся номер достаётся следующему созданному телу.
    /// Порт хранит листья в [`Self::nodes`] с ключом-номером — это порт-сторонняя раскладка, у
    /// движка её нет, — и без стирания новое тело унаследовало бы чужой лист: точку патруля,
    /// запомненного врага, ногу маршрута автобуса. А через [`Self::spent`] — ещё и «уже отходил»,
    /// то есть не сходило бы вовсе.
    ///
    /// ⚡ Достижимо КАЖДЫЙ ХОД: `_bus_turn.act` на `china_town` делает `disappear` двух автобусов и
    /// `spawnz` двух новых по `on_start_turn`.
    ///
    /// [`PanicPlayer`] отпускается той же дорогой, какой его отпускает движок
    /// (`sub_5AD010`: `sub_515A20(this)` + `this[1] = 0`), и только когда занят ИМЕННО этим телом.
    ///
    /// F1.2: тело вычёркивается и из [`Self::order`] с фиксапом курсора (`sub_596870`'s own
    /// fixup: индекс < курсора сдвигает курсор влево; == курсора — курсор остаётся на индексе
    /// и сам указывает на следующего).
    pub fn forget_body(&mut self, body: usize) {
        self.nodes.remove(&body);
        self.spent.remove(&body);
        self.repositioned.remove(&body);
        self.new_enemy_interrupts.remove(&body);
        self.move_points_events.remove(&body);
        self.fire_refused.remove(&body);
        self.forget_from_order(body);
        if self.panic_player.assigned() == Some(body) {
            self.panic_player.busy(false);
        }
    }

    /// F1.2: вычеркнуть тело из списка детей с фиксапом курсора — `sub_596870`'s own
    /// bookkeeping, общий для [`Self::forget_body`] и reep'а [`Self::service`].
    fn forget_from_order(&mut self, body: usize) {
        if let Some(index) = self.order.iter().position(|&child| child == body) {
            self.order.remove(index);
            if index < self.cursor {
                self.cursor -= 1;
            }
            // index == cursor: курсор остаётся НА индексе — после удаления он указывает на
            // следующего ребёнка, как у движка.
        }
    }

    /// ⭐ `R4a2b`: номера тел, за которыми эта сторона держит лист — включая уже отходивших.
    ///
    /// Не то же, что [`Self::still_holding`]: там отходившие отфильтрованы, а унаследовать чужой
    /// лист новый жилец слота может как раз через них — «уже отходил» и есть второй из двух
    /// исходов, названных у [`Self::forget_body`].
    #[must_use]
    pub fn bodies_with_nodes(&self) -> Vec<usize> {
        self.nodes.keys().copied().collect()
    }

    /// F1.2: порядок детей дерева — [`Self::order`] как он есть. Порядок ВСТАВКИ (первого
    /// появления), не порядок номеров; шов для красной пробы
    /// `the_child_list_order_is_insertion_order_not_body_number`.
    #[must_use]
    pub fn child_order(&self) -> &[usize] {
        &self.order
    }

    /// F1.2: курсор — индекс текущего ребёнка в [`Self::child_order`]; `== len` — ход доигран.
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// F2.2 (G4): накопленный вес завершённых детей — `this+12`, числитель полосы прогресса
    /// вместе с долей курсорного ребёнка.
    #[must_use]
    pub fn completed_weight(&self) -> f32 {
        self.completed_weight
    }

    /// M8.3: the bodies still holding the turn, with the state each is parked in -- what the frame
    /// budget's "this is a bug" line needs in order to name names.
    ///
    /// F1.2: «кто держит ход» — курсорная истина (`order[cursor..]`), не фильтр по `spent`:
    /// истина у движка одна — курсор; `spent` — производный кэш.
    #[must_use]
    pub fn still_holding(&self) -> Vec<(usize, Option<NodeState>)> {
        self.order[self.cursor.min(self.order.len())..]
            .iter()
            .map(|body| (*body, self.nodes.get(body).map(|node| node.state())))
            .collect()
    }

    #[must_use]
    pub fn spent_count(&self) -> usize {
        self.spent.len()
    }

    /// A fresh turn: nobody has played out and the frame budget starts over.
    ///
    /// The NODES are kept. A leaf's state is what the body remembers between turns -- in the
    /// original it is a field of a tree that outlives the turn, not something rebuilt per turn.
    ///
    /// F1.2: курсор — на начало списка детей, накопитель веса — в ноль (`this+2 = 0`,
    /// `this+12 = 0`). ⚠️ Механизм сброса курсора у движка НЕ найден (вероятно, observer
    /// `{side, 0}` — событие «ход стороны начался», на которое подписан корень); порт
    /// сбрасывает его здесь, в [`SidePlayer::begin_turn`] — записано в
    /// `oracle/KNOWN_DIVERGENCES.md`.
    pub fn begin_turn(&mut self) {
        self.spent.clear();
        self.frames = 0;
        self.cursor = 0;
        self.completed_weight = 0.0;
        // The engine's phase field is `1` at the top of a turn, which is what re-opens the
        // choose-a-firing-cell block -- see `AiSide::repositioned`.
        self.repositioned.clear();
        // M12 (P1-14): the bot dispatchers' own `a2 == nullptr` call, which is the ONLY writer of
        // phase `0` and therefore the only thing that re-opens their panic gate -- see
        // `super::ai_bot::BotNode::begin_turn`. Without it `sub_5AD060` would run once in a bot's
        // whole life, because the dispatcher's tail writes `1` and not `0`.
        for node in self.nodes.values_mut() {
            if let Node::Bot(bot) = node {
                bot.begin_turn();
            }
        }
        // KDR-131 волна D: тот же вызов у `IndifferentNode` (`sub_59AA50`) -- см.
        // [`Self::indifferent_gated`].
        self.indifferent_gated.clear();
        // F2.1: непоставленные события «нет очков» сгорают на границе хода — очки
        // восстановлены, доставлять некуда (см. доку поля).
        self.move_points_events.clear();
        // KDR-113: отказ выстрела — пер-ходное состояние, новый ход пробует снова.
        self.fire_refused.clear();
    }

    /// One frame of this side -- `CompoundNode::slot2` (`sub_596870`), the port's own reading.
    ///
    /// F1.2 (G2): ровно ОДИН ребёнок — курсорное тело `order[cursor]` — получает полный кадр
    /// («v7 = ТОЛЬКО курсорный ребёнок: slot2(child, done)»); остальные обслуживаются
    /// ([`Self::service`], `sub_5969D0`). Курсор == хвост — ход стороны доигран. Ребёнок,
    /// сообщивший «отходил», приносит свой вес (`slot4` = 1.0) в накопитель, курсор сдвигается.
    pub fn tick(&mut self, world: &mut dyn AiWorld) -> SideTick {
        let bodies = world.side_bodies(self.side);
        if bodies.is_empty() {
            return SideTick {
                done: true,
                fraction: self.completed_weight,
                acted: None,
                exhausted: false,
                holding: 0,
                census: Census::default(),
            };
        }
        let spent_before = self.spent.len();
        let weight_before = self.completed_weight;
        let in_combat = world.in_combat();

        // F1.3 (G1): `sub_5969D0()` — обслуживание ВСЕГДА, даже когда ход доигран: reep
        // остановленных детей с фиксапом курсора, доставка прерываний ходьбы (ретейк),
        // tick(NULL) некурсорных.
        self.service(world, &bodies);

        // F1.3: догоняющее завершение. Ходьба очередью отмечает тело «отходившим» РАНЬШЕ,
        // чем играет его активность (M7.7: одна нога = ход); движок в такой момент держит
        // ходящего ребёнка КУРСОРНЫМ, пока его слот `+0x10` занят (пре-гейт BUSY). Порт
        // повторяет это наблюдаемое: курсор стоит на сыгравшем теле, пока его активность
        // играет, — и завершает ребёнка тем же кадром, как только слот свободен.
        while let Some(&body) = self.order.get(self.cursor) {
            if !self.spent.contains(&body) || world.activity_owner() == Some(body) {
                break;
            }
            self.completed_weight += 1.0;
            self.cursor += 1;
        }

        let mut census = Census::default();
        // M8.1: an activity playing IS progress (see the constants' own docs). F1.2: как и у
        // движка, кадр держит только активность КУРСОРНОГО ребёнка — чужие ходьбы его не
        // замораживают, но и его собственная ждёт в том числе в этом флаге.
        let mut any_action_playing = false;

        let mut sit_report: Option<usize> = None;
        // F1.2: актор кадра — ТОЛЬКО курсорное тело (`sub_596870` не спрашивает никого,
        // кроме курсорного ребёнка). Условия `actor.is_none() && !sensed.previous_action_busy`
        // ниже сохранены как есть: для одного тела они отвечают то же, а busy-гейт теперь
        // пер-тельный (G3, F1.1).
        let mut actor: Option<(usize, NodeState, Sensed, bool)> = None;
        // F1.2: курсорный ребёнок. Ниже — прежний цикл `1304-1928`, исполняемый ровно один
        // раз, для него; записан одноитерационным циклом, чтобы `continue` ветвей сохранили
        // прежний смысл.
        let Some(&cursor_body) = self.order.get(self.cursor) else {
            // Курсор == хвост: дети доиграли (возможно, прямо в каскаде выше).
            return SideTick {
                done: true,
                fraction: self.fraction_of(),
                acted: None,
                exhausted: false,
                holding: 0,
                census: Census::default(),
            };
        };
        for &body in std::iter::once(&cursor_body) {
            // ⭐ KDR-113: the sighting that stopped this body's walk (`sub_5C0F20`'s code 5)
            // is delivered in `service` for EVERY body now -- the engine's walk interrupt does
            // not ask whether the body had finished its turn, it retakes the turn. The CODE
            // itself is delivered to the node at its next Attack-state tick, where the handlers
            // clear `*(this+9)`.
            if self.spent.contains(&body) {
                // Курсорное тело сыграло, но его активность ещё играет — кадр ждёт её
                // (см. каскад выше); нового решения эта ветка не принимает.
                any_action_playing = true;
                continue;
            }
            // KDR-131: `mut` because the ignore-list re-focus below may move the node's target
            // onto the next visible enemy, with its own angle/line answers re-asked per target.
            let mut sensed = world.sense(body);
            if sensed.previous_action_busy {
                any_action_playing = true;
            }
            // F2.1 (G5): событие «кончились мувпоинты» этого тела — поле `+0x24` узла.
            // Доставляется в arms'ах ниже (после подавления кода 1: поле одно, у движка
            // последний писатель — свежее событие, а движение только что доиграло).
            let move_points_spent = self.move_points_events.remove(&body);
            // `sub_59CE60`, vtable slot 7 of both classes: a node that has been switched off and
            // has nothing still playing is FINISHED. Asked before the machine is entered, because
            // the side must not hold its turn open waiting on a node that can no longer think --
            // the engine's own state-`6` handler answers "done" and never leaves.
            if self
                .nodes
                .get(&body)
                .is_some_and(|node| node.is_stopped(sensed.previous_action_busy))
            {
                self.spent.insert(body);
                continue;
            }
            census.asked += 1;
            if sensed.target.is_some() {
                census.with_target += 1;
            }
            if sensed.aimed_at_target {
                census.could_fire += 1;
            }
            if !sensed.has_usable_weapon {
                census.unarmed += 1;
            }
            if !sensed.can_act {
                census.spent_points += 1;
            }

            // M7.3: a panicking body does NOT think. In the original panic replaces whoever drives
            // the body (`PanicPlayerImp`) instead of feeding its tree, so the leaf is left exactly
            // as it was and the mood decides the frame.
            //
            // ⚠️ M12 (P1-14): **an `alarmist` is exempt, and that is not a convenience.**
            // `sub_59C6C0` writes the forced-shock byte at the TOP of its body, before its own
            // panic gate, and it is the only writer of that byte in the engine. A caller that
            // stopped ticking the node once the body was shocked would freeze the flag in place
            // and turn a class that panics for ever into one that panicked once. See
            // [`super::ai_civil`].
            if sensed.mood == Mood::Frozen
                && !matches!(sensed.civilian, Some(CivilianBehaviour::Alarmist))
            {
                // Shock: the rest of the turn is lost where it stands.
                self.spent.insert(body);
                if actor.is_none() {
                    actor = Some((body, NodeState::Fixed(State::Base), sensed, false));
                }
                continue;
            }

            // M9: a CIVILIAN is a different node class, not a combat leaf with the fighting turned
            // off. `CivilianNode`/`IndifferentNode`/`FixedNPCNode` come out of their own factory
            // (`sub_5526E0`) and share no state machine with `FixedEnemyNode` -- none of them has a
            // `thinkWeaponSearch` to fall into, which is exactly where this port used to strand
            // them. So the combat leaf is never entered for these bodies at all.
            if let Some(civilian) = sensed.civilian {
                // M12: `CivilianNode::tick` (`sub_59A760`) opens with the SAME gate the two combat
                // leaves do -- `sub_5C3800()` non-zero and the whole eleven-state switch is skipped,
                // `*a2 = 1` (played out) and `return 1.0`, without touching a single field. The
                // civilian path used to reach `AiSide::tick` in front of the gate and walk
                // regardless; it does not any more.
                //
                // ⚠️ **The gate's MEANING is unresolved and stays that way.** `sub_5C3800` is
                // `*(dword_7112EC + 16) == 0` with 54 callers across unrelated subsystems, and
                // `docs/audit/recon-civilian-node.md` §4 records two readings of it that cannot be
                // told apart without a runtime capture. What is used here is the polarity this port
                // already committed to for `LeafNode`/`AssaultNode` (`in_combat == false` is the
                // skipping case), so at worst every node in the port is wrong the same way instead
                // of two classes disagreeing.
                if !in_combat {
                    self.spent.insert(body);
                    continue;
                }
                match civilian {
                    // `IndifferentNode` (`sub_59AA50`) — «подготовка паники»: в ПЕРВОМ кадре хода
                    // (`phase == 0`, сбрасываемый `begin_turn`) тело отдаётся `PanicPlayerImp`
                    // ([`Self::panic_gate`] с `assign`; KDR-35: на выдаче состояние переснимается),
                    // байт ожидания `+12 = 1`; пока реакция играет (`sub_5AD010`), кадр держится
                    // (`*a2 = 0`, 0.0), затем ход сдаётся (`*a2 = 1`, 1.0). `sub_5C3800`-гейт
                    // оригинал ставит ПЕРЕД выдачей — вне боя ход сдаётся сразу. ПОИСКА ОРУЖИЯ
                    // у класса нет вовсе (recon-contracts §7.1) — в боевые машины он не падает.
                    CivilianBehaviour::Indifferent => {
                        let fresh = self.indifferent_gated.insert(body);
                        let holds = self.panic_gate(body, fresh, world);
                        if !holds {
                            self.spent.insert(body);
                        }
                        continue;
                    }
                    // `FixedNPCNode::tick` (`sub_59A9B0`) просто отдаёт ход — в теле нет НИ
                    // ОДНОГО panic-вызова (callees: 515C40/516550/5164E0), только перезавод
                    // часов idle-клипа. Именно этим два класса `Still` и различаются.
                    CivilianBehaviour::Still => {
                        self.spent.insert(body);
                        continue;
                    }
                    // M12 (P1-12): a real `CivilianNode`. The machine itself runs in `act`,
                    // because several of its states build routes and only one body may move per
                    // frame in this port -- see the module doc.
                    CivilianBehaviour::Wanders { .. } => {
                        // `sub_59AD60` event `5`. Delivered here, before anything decides who
                        // acts, so a civilian shot during somebody else's turn already knows it
                        // by the time its own turn reaches the machine.
                        if let Some(hit) = world.take_civilian_hit(body) {
                            if let Node::Civilian(node) = self
                                .nodes
                                .entry(body)
                                .or_insert_with(|| Node::Civilian(CivilianNode::new()))
                            {
                                // M12 wave 2: the handler needs the world now -- `sub_598AB0`
                                // does not only write fields, it calls `sub_545F70(.., 1)` and
                                // puts the body into a RUN. See [`CivilianWorld::set_gait`].
                                let mut bound = CivilianBody { world, body };
                                node.on_hit(&mut bound, Some(hit));
                            }
                        }
                        if sensed.can_act {
                            if actor.is_none() && !sensed.previous_action_busy {
                                actor = Some((
                                    body,
                                    NodeState::Civilian(CivilianState::Root),
                                    sensed,
                                    false,
                                ));
                            }
                        } else {
                            self.spent.insert(body);
                        }
                        continue;
                    }
                    // M12 (P1-14): the three bot classes. Same shape as the civilian arm and for
                    // the same reason -- their states build routes and queue walks, and this port
                    // moves one body per frame.
                    CivilianBehaviour::Bot { kind } => {
                        // `sub_5AD6D0(this + 5, 7)` subscribed the node to "кончились мувпоинты",
                        // and this delivers it. It is NOT a shortcut for ending the turn: every
                        // one of the six handlers tests `+24 == 7` itself, clears the field and
                        // ends the turn from inside the machine, which is what stops a bot walking
                        // one hex per frame for ever. F2.1: событие приходит КАНАЛОМ
                        // ([`AiWorld::take_move_points_interrupt`], писатель — мир при
                        // завершении движения с mp == 0), как у боевых классов.
                        if move_points_spent {
                            if let Node::Bot(node) = self
                                .nodes
                                .entry(body)
                                .or_insert_with(|| Node::Bot(BotNode::new(kind)))
                            {
                                node.on_event(super::ai_bot::EVENT_OUT_OF_POINTS);
                            }
                        }
                        if actor.is_none() && !sensed.previous_action_busy {
                            let state = self
                                .nodes
                                .get(&body)
                                .map_or(NodeState::Bot(BotState::Searching), |node| node.state());
                            actor = Some((body, state, sensed, false));
                        }
                        continue;
                    }
                    // The bus has no such observer -- `sub_59A660` subscribes to nothing and no
                    // handler of it reads an event field. A bus out of move points is therefore
                    // declared played out by the caller, which is this port's own answer and is
                    // recorded in `oracle/KNOWN_DIVERGENCES.md`.
                    CivilianBehaviour::Bus => {
                        if sensed.can_act {
                            if actor.is_none() && !sensed.previous_action_busy {
                                let state = self
                                    .nodes
                                    .get(&body)
                                    .map_or(NodeState::Bus(BusState::Classify), |node| {
                                        node.state()
                                    });
                                actor = Some((body, state, sensed, false));
                            }
                        } else {
                            self.spent.insert(body);
                        }
                        continue;
                    }
                    // M12 (P1-14): the alarmist, which is NOT gated on move points -- it never
                    // walks, and a body with an empty budget still forces its own panic byte and
                    // still burns its turn on the reaction.
                    CivilianBehaviour::Alarmist => {
                        if actor.is_none() && !sensed.previous_action_busy {
                            actor = Some((body, NodeState::Alarmist, sensed, false));
                        }
                        continue;
                    }
                }
            }

            // M11: where this body stands, for `thinkPursuit`'s "дошел до заданной точки" test. The
            // chased cell lives on the NODE (`+72/+76`), so the comparison cannot be made in
            // `sense`.
            let here = world.body_hex(body);
            let assault = sensed.assault;
            // M11 seams the world has to be told about AFTER the node has thought; collected here
            // because the node entry holds a mutable borrow while it does.
            let mut drop_shot_at = false;
            // KDR-131 волна C: «я увидел врага!» уезжает в мир с РАДИУСОМ своего класса —
            // 34.0 у гвардии (`0x697c20`), 22.0 у штурмовика и патруля (`0x697c3c`/`0x697c30`).
            let mut alert_about: Option<(usize, f32)> = None;
            let mut consume_trigger: Option<PursuitTrigger> = None;

            let entry = self.nodes.entry(body).or_insert_with(|| {
                if assault {
                    Node::Assault(AssaultNode::new())
                } else if sensed.patrols && !sensed.tech {
                    // KDR-131 волна C: `patrol` — ОТДЕЛЬНЫЙ класс (7 состояний, свой
                    // диспетчер `sub_59F910`); `patroltech` остаётся на листе — у техники
                    // из трёх состояний нет ни лечения, ни сбора, ни охоты за оружием.
                    Node::Patrol(PatrolNode::new())
                } else {
                    Node::Fixed(LeafNode::new())
                }
            }); // KDR-131: re-focus the node through its own ignore list -- the engine's
                // `sub_5B7F10(visible, ignore, &rest)` difference, run against the NODE's set. The
                // first surviving target becomes the focus this frame; the second is `next_target`,
                // what interrupt `1` ("нет линии огня") hands the node when it drops the current one.
                // With an empty list nothing is re-asked, so every world and test written before
                // KDR-131 keeps asking exactly what it used to.
            let ignored: &[usize] = match entry {
                Node::Fixed(node) => node.ignored_targets(),
                Node::Assault(node) => node.ignored_targets(),
                Node::Patrol(node) => node.ignored_targets(),
                Node::Civilian(_) | Node::Bot(_) | Node::Bus(_) | Node::Alarmist(_) => &[],
            };
            {
                let mut visible = world.visible_targets(body);
                if visible.is_empty() {
                    if let Some(current) = sensed.target {
                        visible.push(current);
                    }
                }
                let live: Vec<usize> = visible
                    .into_iter()
                    .filter(|target| !ignored.contains(target))
                    .collect();
                sensed.next_target = live.get(1).copied();
                match live.first().copied() {
                    // The focus is already the target `sense` named: nothing is re-asked, and
                    // every world and test written before KDR-131 keeps its answers.
                    Some(focus) if sensed.target == Some(focus) => {}
                    Some(focus) => {
                        sensed.aimed_at_target = world.aimed_at(body, focus);
                        sensed.turned_onto_target = world.turned_onto(body, focus);
                        sensed.target_hex = world.body_hex(focus);
                        sensed.target = Some(focus);
                    }
                    None => {
                        sensed.target = None;
                        sensed.aimed_at_target = false;
                    }
                }
            }
            // M12 (P1-11): the engine chooses a firing cell in TWO different places, and they do
            // not use the same comparator -- see `AiSide::comparator_for`. This says which of the
            // two this frame is: `thinkBase` handing the node over to `thinkAttack`, or
            // `thinkAttack` opening a turn it was already in.
            let mut left_base = false;
            // KDR-131: the engine's thinkAttack ORDER is "pick the firing cell FIRST
            // (`*(this+12) == 1`), switch on the interrupt AFTER" -- the phase-1 reposition block
            // falls into the interrupt switch only when the winner is the body's own cell. So on
            // the pass whose cell choice is still AHEAD of the node, code `1` ("нет линии огня")
            // must not reach the state machine: it would spend a body's turn before it ever
            // repositioned. The pass is this port's `first_pass` (`repositioned` is cleared at
            // `begin_turn`, the engine's phase `1` is written at the turn boundary); a body whose
            // comparator answers no cell at all (in-range guard, `fixedtech`) skips the choice and
            // therefore the suppression too.
            let first_pass = !self.repositioned.contains(&body);
            let ticked = match entry {
                Node::Fixed(node) => {
                    let mut ins = inputs_from(in_combat, &sensed);
                    // KDR-131: the kit cell lives ON the node (`+64/+68`), like the chase cell on
                    // the assault class -- once `thinkBase` has parked the node in `KitTake`, the
                    // world's fresh answer no longer decides where it walks.
                    if node.state() == State::KitTake {
                        ins.kit_site = node.kit_target();
                    }
                    // KDR-131 волна A: у состояний охоты за оружием тот же слот `+64/+68`
                    // несёт клетку ПРЕДМЕТА. Тело `sub_59EC80` зовёт `sub_5B59A0` внутри
                    // `thinkWeaponSearch` — свежим ответом мира на каждом проходе, а
                    // `thinkWeaponTake` судит «предмет пропал» по ЗАПАСЁННОЙ клетке.
                    // Безоружность — достаточное условие парковки: переход Base ->
                    // WeaponSearch происходит в том же проходе диспетчера, и вопросы
                    // мира должны быть готовы ДО него. `kit_site` в этих состояниях
                    // сбрасывается: два продюсера одного слота не спорят.
                    let weapon_hunt = node.state() == State::WeaponSearch
                        || node.state() == State::WeaponTake
                        || !ins.has_usable_weapon;
                    if node.state() == State::WeaponSearch
                        || (!ins.has_usable_weapon && node.state() != State::WeaponTake)
                    {
                        node.set_kit_target(sensed.weapon_site);
                    }
                    if weapon_hunt {
                        ins.kit_site = None;
                        ins.weapon_site_known = node.kit_target().is_some();
                        ins.weapon_taken = false;
                        // Достижимость клетки предмета узел проверяет самим маршрутом
                        // (`act`): «route есть, пока тело способно идти».
                        ins.route_available = ins.can_act;
                    }
                    // KDR-131 волна A1: `route_available` у `thinkReturn2Base` — про МАРШРУТ
                    // ДОМОЙ, а не к цели (`sense` отвечает целевой достижимостью): дом есть
                    // и тело способно идти → шаг делается в `act`, пустой маршрут честно
                    // доигрывает ход.
                    if node.state() == State::Return2Base {
                        ins.route_available = ins.can_act && world.spawn_hex(body).is_some();
                    }
                    // KDR-131 волна B1: `sub_59D950`/`sub_5A13D0` зовут `sub_5B85B0` в самом
                    // верху thinkBase/thinkPatrol — вопрос мира обязан звучать ДО решения
                    // обработчика, поэтому он здесь, в тике, а не в `act`. Один раз на кадр
                    // МЫШЛЕНИЯ: пока играет активность, обработчик не запускается вовсе.
                    if node.state() == State::Base && !sensed.previous_action_busy {
                        world.self_heal(body);
                    }
                    if ins.interrupt == Interrupt::NoLineOfFire
                        && first_pass
                        && Self::comparator_for(&sensed, node.state() == State::Base).is_some()
                    {
                        ins.interrupt = Interrupt::None;
                    }
                    // F2.1 (G5): код 7 — из канала, не из `can_act`. После подавления кода 1:
                    // у движка поле одно, последний писатель — свежее событие.
                    if move_points_spent {
                        ins.interrupt = Interrupt::OutOfMovePoints;
                    }
                    let before = node.state();
                    // KDR-113 (merge поверх дерева KDR-131): the sighting's CODE is the engine's
                    // `*(this+9)`, consumed by `thinkAttack` itself -- so it is delivered on the
                    // node's first tick that reaches `tick_attack` (the state is entered one pass
                    // earlier, by `tick_base`'s "target found" branch, which reads no interrupt),
                    // and cleared right after, exactly where the handlers write `*(this+9) = 0`.
                    // Delivery stands AFTER the code-1 suppression above: the engine's one field
                    // is written by the last writer. An assault node gets the unspent walk back
                    // but NOT the code: its `thinkAttack` (`sub_5A5730`) is unread, and inventing
                    // its interrupt handling is exactly what this port does not do.
                    if before == State::Attack
                        && ins.interrupt == Interrupt::None
                        && self.new_enemy_interrupts.remove(&body)
                    {
                        ins.interrupt = Interrupt::NewEnemy;
                        // The engine's handlers answer codes 4/5 with `phase = 1` -- and phase `1`
                        // is what re-opens the choose-a-firing-cell block on the next pass. This
                        // set is the port's stand-in for that block's gate, so it re-opens the
                        // same way: a retaken turn may choose its firing cell again.
                        self.repositioned.remove(&body);
                    }
                    let ticked = node.tick(&ins);
                    left_base = before == State::Base && node.state() == State::Attack;
                    if before == State::Attack {
                        // The handler had its frame (or the state left Attack for another
                        // reason); the field does not outlive it.
                        self.new_enemy_interrupts.remove(&body);
                    }
                    // KDR-131 волна C: `sub_59D950`'s ветка СВОЕЙ цели (`sub_5B4950` нашёл,
                    // не доклад группы) печатает «я увидел врага!» и рассылает его СВОИМ с
                    // радиусом 34.0 — дальше, чем слышат штурмовики/патруль: гвардия стоит
                    // на посту и держит большую связь. Ветка группы (`sub_5B4AC0`) не
                    // рассылает — врага увидел кто-то другой, его «я увидел» уже разошлось.
                    if left_base && !sensed.group_spotted_enemy {
                        if let Some(target) = sensed.target {
                            alert_about = Some((target, AI_ALERT_RANGE_FIXED));
                        }
                    }
                    ticked
                }
                Node::Assault(node) => {
                    let mut ins = inputs_from(in_combat, &sensed);
                    // KDR-131 хвост: событие 3 (смерть) assault-половина — `sub_5A4650`:
                    // репортёр доклада умер → доклад снят целиком, «сообщили» больше не
                    // открывает погоню.
                    world.forget_dead_report(body);
                    // KDR-131 волна B1: `sub_5A6650` (thinkFixed) зовёт `sub_5B85B0` в своём
                    // верху — та же проводка, что у стационарного листа выше.
                    if node.state() == AssaultState::Fixed && !sensed.previous_action_busy {
                        world.self_heal(body);
                    }
                    // KDR-131 волна A: охота за оружием штурмового класса живёт на chase-паре
                    // (`+72/+76`, порт-сжатие из доки `AssaultNode::tick_weapon_search`).
                    // В `WeaponSearch` клетка перечитывается из мира КАЖДЫЙ кадр (тело
                    // `sub_5A7480` зовёт `sub_5B59A0` на каждом проходе); безоружность —
                    // достаточное условие, чтобы вопрос мира опередил вход в состояние.
                    // У техники (`assaulttech`) оружейных состояний нет вовсе.
                    if node.state() == AssaultState::WeaponSearch
                        || (!ins.has_usable_weapon
                            && !ins.tech
                            && node.state() != AssaultState::WeaponTake)
                    {
                        node.set_remembered_enemy(sensed.weapon_site);
                    }
                    // The chase memory is the node's, so these two inputs are filled from it.
                    ins.remembered_enemy_position = node.remembered_enemy().is_some();
                    ins.at_remembered_position =
                        node.remembered_enemy().is_some() && node.remembered_enemy() == here;
                    // KDR-131 волна C: `sub_5A6F40` (state 7) зовёт общий ходячий помощник
                    // `sub_5B8230(this+72)`; его «0» (прибытие/пустой маршрут) пишет
                    // `state = 0`. У порта помощника выполняет `act` (ходьба + хвост подбора),
                    // поэтому честное значение здесь — «ещё не ответило» (`false`): кадр
                    // держится, пока `act` не доведёт ходьбу и не переведёт узел сам. Прежняя
                    // константа `true` заставляла WaitMove проваливаться в thinkFixed без
                    // единого шага к погоне — тело в `act` возвращало `None` и рапортовало
                    // `GaveUp` на месте.
                    // KDR-131: same order argument as the fixed arm -- `sub_5A5B10` runs its
                    // `sub_5A5730` cell choice on phase 1 BEFORE the interrupt switch. The assault
                    // class always has a cell choice on the retake (`sub_5A5730`), so the
                    // suppression is unconditional here.
                    if ins.interrupt == Interrupt::NoLineOfFire && first_pass {
                        ins.interrupt = Interrupt::None;
                    }
                    // F2.1 (G5): код 7 из канала — как у фиксированной ветки выше.
                    if move_points_spent {
                        ins.interrupt = Interrupt::OutOfMovePoints;
                    }
                    // `sub_5A44A0` refuses to raise the shot-at flag while the node sits in state
                    // 2, 3 or 4 -- so a body shot at while attacking must not remember it.
                    if ins.shot_at
                        && matches!(
                            node.state(),
                            AssaultState::Attack
                                | AssaultState::WeaponSearch
                                | AssaultState::WeaponTake
                        )
                    {
                        ins.shot_at = false;
                        drop_shot_at = true;
                    }
                    let before = node.state();
                    let ticked = node.tick(&ins);
                    // "я увидел врага!" -- the three handlers that print it all follow it with
                    // `sub_596A40(..., 22.0)` (`0x697c3c`), which is what raises
                    // `enemy_reported` on the allies.
                    if let Some(target) = sensed.target {
                        if matches!(
                            before,
                            AssaultState::Fixed | AssaultState::LookRound | AssaultState::Pursuit
                        ) {
                            alert_about = Some((target, AI_ALERT_RANGE_ASSAULT));
                        }
                    }
                    if before != AssaultState::Pursuit && node.state() == AssaultState::Pursuit {
                        consume_trigger = node.last_trigger();
                    }
                    ticked
                }
                // KDR-131 волна C: `PatrolEnemyNode` (`sub_59F910`) — свой набор входных
                // правок, по тем же правилам, что у двух других классов.
                Node::Patrol(node) => {
                    let mut ins = inputs_from(in_combat, &sensed);
                    // KDR-131 хвост: событие 3 (смерть), patrol-половина `sub_59FA50`:
                    // пациент `+56` умер → поле снято, лечение мёртвого не планируется.
                    // (Вторая половина — цель `+44` — у порта не хранится: цель перечитывается
                    // из мира каждый кадр, и мёртвое тело в выборку не попадает.)
                    if let Some(patient) = node.patient() {
                        if world.body_gone(body, patient) {
                            node.set_patient(None);
                        }
                    }
                    // `sub_5B85B0` зовут в верху thinkPatrol/thinkWeaponSearch/thinkThingTake/
                    // thinkCure (по телам всех четырёх обработчиков) — до машины.
                    if matches!(
                        node.state(),
                        PatrolState::Patrol
                            | PatrolState::WeaponSearch
                            | PatrolState::ThingTake
                            | PatrolState::Cure
                    ) && !sensed.previous_action_busy
                    {
                        world.self_heal(body);
                    }
                    // Охота за оружием живёт на ТОЙ ЖЕ паре `+80/+84`, что и точка патруля:
                    // `sub_5B59A0(me, this+20)` пишет клетку предмета прямо в неё.
                    if node.state() == PatrolState::WeaponSearch
                        || (!ins.has_usable_weapon
                            && !ins.has_grenade
                            && node.state() != PatrolState::WeaponTake)
                    {
                        node.set_patrol_target(sensed.weapon_site);
                    }
                    if node.state() == PatrolState::WeaponSearch
                        || node.state() == PatrolState::WeaponTake
                    {
                        ins.kit_site = None;
                        ins.weapon_site_known = node.patrol_target().is_some();
                        ins.weapon_taken = false;
                        ins.route_available = ins.can_act;
                    }
                    // Пациент и его досягаемость:.patient живёт на узле (+56), дистанцию
                    // спрашивает мир (`sub_5B59FAD0`, порог 1.5).
                    ins.patient_in_reach = match node.patient() {
                        Some(p) => world
                            .bodies_distance(body, p)
                            .is_none_or(|d| d <= CURE_REACH),
                        None => false,
                    };
                    // «Стоим на запомненной точке» (`+80/+84 == here`): сбор на точке,
                    // сдача погони. Тот же вопрос, что у chase-пары штурмовика.
                    ins.at_remembered_position =
                        node.patrol_target().is_some() && node.patrol_target() == here;
                    // `sub_59FD00`'s резерв на ретейке — как у штурмовой ветки: код 1 не
                    // должен списать ход до выбора клетки обстрела.
                    if ins.interrupt == Interrupt::NoLineOfFire && first_pass {
                        ins.interrupt = Interrupt::None;
                    }
                    // F2.1 (G5): код 7 из канала — как у двух других классов.
                    if move_points_spent {
                        ins.interrupt = Interrupt::OutOfMovePoints;
                    }
                    let before = node.state();
                    let ticked = node.tick(&ins);
                    // «я увидел врага!» у патруля — в thinkPatrol/thinkThingTake/thinkCure/
                    // thinkPursuit, всегда с 22.0 (`0x697c30`); thinkAttack не рассылает.
                    if let Some(target) = sensed.target {
                        if node.state() == PatrolState::Attack
                            && matches!(
                                before,
                                PatrolState::Patrol
                                    | PatrolState::ThingTake
                                    | PatrolState::Cure
                                    | PatrolState::Pursuit
                            )
                        {
                            alert_about = Some((target, AI_ALERT_RANGE_ASSAULT));
                        }
                    }
                    if before != PatrolState::Pursuit && node.state() == PatrolState::Pursuit {
                        consume_trigger = node.last_trigger();
                    }
                    ticked
                }
                // Unreachable by construction: the civilian arm above `continue`s before this,
                // and nothing else ever puts a `Node::Civilian` in the map. Reported as "played
                // out" rather than silently ticked on the wrong machine, so a future caller that
                // does reach here loses a turn instead of gaining an enemy leaf's behaviour.
                Node::Civilian(_) | Node::Bot(_) | Node::Bus(_) | Node::Alarmist(_) => {
                    super::ai_node::Ticked {
                        fraction: 1.0,
                        turn_spent: true,
                        steps: 0,
                    }
                }
            };
            if drop_shot_at {
                world.forget_being_shot_at(body);
            }
            if let Some((target, range)) = alert_about {
                world.alert_allies(body, target, range);
            }
            if let Some(which) = consume_trigger {
                let cell = world.take_pursuit_trigger(body, which);
                if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                    node.set_remembered_enemy(cell);
                }
                // KDR-131 волна C: у патруля клетка триггера пишется в ТО ЖЕ поле, что и
                // точка патруля (`+80/+84`), — погоня и маршрут живут на одной паре.
                if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                    node.set_patrol_target(cell);
                }
            }
            let state_now = self
                .nodes
                .get(&body)
                .map_or(NodeState::Fixed(State::Base), |node| node.state());
            if ticked.turn_spent {
                // M7.7: `thinkPatrol` is state 0 of `PatrolEnemyNode` the way `thinkBase` is state
                // 0 of `FixedEnemyNode` -- a patrolling body with nothing to attack does not stand
                // still, it walks to a point near itself and THAT is its turn. This port models one
                // leaf shape for both, so the patrol leg happens here, after the node has reported
                // the turn played out.
                //
                // Such a body is deliberately NOT marked spent yet: only one body acts per frame,
                // so marking them all on the frame their nodes first报 played out would leave
                // exactly one body of a patrolling side ever walking. It is marked in `act`, once
                // it has had its leg -- or been refused one.
                if sensed.patrols && sensed.target.is_none() && sensed.can_act {
                    if actor.is_none() && !sensed.previous_action_busy {
                        actor = Some((body, NodeState::Fixed(State::Base), sensed, false));
                    }
                    continue;
                }
                // M11: an assault body that has ended its turn in `thinkPursuit` still owes the
                // world the walk toward the cell it is chasing -- the same shape as the patrol leg
                // above, and for the same reason (one actor per frame).
                if matches!(state_now, NodeState::Assault(AssaultState::Pursuit)) && sensed.can_act
                {
                    if actor.is_none() && !sensed.previous_action_busy {
                        actor = Some((body, state_now, sensed, false));
                    }
                    continue;
                }
                // KDR-131 хвост (B6): не-да ветка `sub_5B6D30` (`sub_59CEB0`, после
                // `sub_5B60F0 == 0`) — у движка сесть происходит ВНУТРИ того же прохода
                // обработчика, где ход сдан; у порта отходившее тело акт не получает, поэтому
                // присед играется здесь, до пометки «отходил». Отказ мира (`527F40`) ход уже
                // не спасает — возвращаемое значение, как у движка, игнорируется.
                if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                    if node.take_sit_down_request().is_some() {
                        let _ = world.sit_down(body);
                        sit_report = Some(body);
                    }
                }
                self.spent.insert(body);
                continue;
            }
            if actor.is_none() && !sensed.previous_action_busy {
                actor = Some((body, state_now, sensed, left_base));
            }
        }

        let acted = if let Some(body) = sit_report {
            Some(Act::SitDown { body })
        } else {
            actor.and_then(|(body, state, sensed, from_base)| {
                self.act(world, body, state, &sensed, from_base)
            })
        };

        // F1.2: завершение курсорного ребёнка — порт-версия `sub_596870`'s
        // `if (*done == 1) { this+12 += child->slot4(); курсор = следующий; }`. «Отходил» =
        // тело в `spent` — и ветви тика, и `act` (ходьба-очередь, отказ мира и т.д.).
        // Активность самого ребёнка, ещё играющая, завершение держит (см. каскад в начале
        // кадра): у движка ходящий ребёнок и остаётся курсорным, пока его слот занят.
        if let Some(&body) = self.order.get(self.cursor) {
            if self.spent.contains(&body) && world.activity_owner() != Some(body) {
                self.completed_weight += 1.0;
                self.cursor += 1;
            }
        }

        // F2.2: кадр, ждущий активность курсорного ребёнка (сыгравшего, но ещё играющего),
        // — тоже прогресс: активность ВИДИМА.
        if !any_action_playing {
            if let Some(&body) = self.order.get(self.cursor) {
                any_action_playing =
                    self.spent.contains(&body) && world.activity_owner() == Some(body);
            }
        }

        // The safety net counts frames WITHOUT PROGRESS, not frames: a side of twenty patrolling
        // bodies legitimately takes a walk's worth of frames each, and a wall-clock budget would
        // cut the turn short mid-patrol. Progress is anything moving: a body playing out, or an
        // action being performed.
        if self.spent.len() != spent_before
            || self.completed_weight != weight_before
            || acted.is_some()
        {
            self.frames = 0;
        } else {
            self.frames += 1;
        }
        // M8.1: waiting on an activity that is visibly playing is not the stall this net catches --
        // it gets its own, much larger ceiling. See `MAX_FRAMES_WHILE_ACTION_PLAYS`.
        let budget = if any_action_playing {
            MAX_FRAMES_WHILE_ACTION_PLAYS
        } else {
            MAX_FRAMES_PER_TURN
        };
        let exhausted = self.frames >= budget;
        // F1.2: ход доигран, когда курсор == хвост (`sub_596870`'s `*done = 1`).
        let done = self.cursor >= self.order.len() || exhausted;
        SideTick {
            done,
            // F2.2: числитель — накопитель веса + доля курсорного ребёнка; знаменатель —
            // число детей (reep уменьшает знаменатель — «остановленный ребёнок исчезает
            // из slot4»). Детали — на [`Self::fraction_of`].
            fraction: self.fraction_of(),
            acted,
            exhausted,
            holding: self.order.len().saturating_sub(self.cursor),
            census,
        }
    }

    /// F2.2 (G4): `sub_557040`'s quotient — `this+12` (накопитель завершённых детей) плюс доля
    /// курсорного ребёнка, делённые на вес корня. У листа вес = 1.0 (`sub_59AE10`), доля
    /// бинарная; курсорное тело, уже отмеченное «отходившим», весит полный 1.0, даже если его
    /// завершение ещё держит играющая активность. Знаменатель — [`Self::order`].len(): reep
    /// вычёркивает ребёнка и из знаменателя («остановленный ребёнок исчезает из slot4»).
    /// ⚠️ При будущем `SubteamNode` знаменатель = СУММА весов детей (`sub_596930`), не их
    /// число — слот под это готов.
    fn fraction_of(&self) -> f32 {
        if self.order.is_empty() {
            return 0.0;
        }
        let child = match self.order.get(self.cursor) {
            Some(&body) if self.spent.contains(&body) => 1.0,
            _ => 0.0,
        };
        (self.completed_weight + child) / self.order.len() as f32
    }

    /// F1.3 (G1): `sub_5969D0` — обслуживание детей, выполняемое КАЖДЫЙ кадр, даже когда
    /// ход уже доигран. Две половины тела:
    ///
    /// * **reep** — ребёнок, отвечающий слотом 7 «остановлен и ничего не играет»
    ///   ([`Node::is_stopped`]), снимается с дерева: из [`Self::nodes`] и из [`Self::order`],
    ///   с фиксапом курсора (индекс < курсора — курсор влево; == курсора — курсор остаётся на
    ///   индексе, теперь указывая на следующего). Тела, покинувшие сторону (`side_bodies`
    ///   их больше не называет), снимаются целиком — прежняя пара «`spent.retain` +
    ///   `node.stop()`» заменена этим; их активность играть уже не может, владелец мёртв.
    ///   ⚠️ Прежняя остановка «на месте» (state 6 с сохранением узла) ушла: reep движка
    ///   удаляет ребёнка, а узел привязан к сущности, которой больше нет — новый жилец
    ///   номера получает свежий лист (тот же ответ, что [`Self::forget_body`]).
    /// * **доставка прерываний ходьбы** — ⭐ KDR-113, для КАЖДОГО тела (прежде — в цикле
    ///   тика, до проверки «отходил»): sighting снимает «отходил» и возвращает ход; курсор,
    ///   уже прошедший тело, возвращается к нему — у движка ходящее тело и не перестаёт
    ///   быть курсорным.
    /// * **tick(NULL)** — каждый ребёнок, кроме курсорного, получает
    ///   [`Node::tick_null`] (`sub_5B8750(this, NULL)`): сброс фазы диспетчера без запуска
    ///   автомата.
    fn service(&mut self, world: &mut dyn AiWorld, bodies: &[usize]) {
        // Список детей пополняется первым появлением тела в `side_bodies` — порядок
        // ВСТАВКИ (≙ спавна), не порядок номеров.
        for &body in bodies {
            if !self.order.contains(&body) {
                self.order.push(body);
            }
        }
        // reep: покинувшие сторону — целиком; остановленные и без активности — тоже
        // (слот 7 = «остановлен и ничего не играет»).
        let mut reap: Vec<usize> = self
            .nodes
            .iter()
            .filter(|(&body, node)| !bodies.contains(&body) || node.is_stopped(false))
            .map(|(&body, _)| body)
            .collect();
        for &body in &self.order {
            if !bodies.contains(&body) && !reap.contains(&body) && !self.nodes.contains_key(&body) {
                // Тело без узла (ещё не тикалось), покинувшее сторону, — просто из списка.
                reap.push(body);
            }
        }
        for body in reap {
            self.nodes.remove(&body);
            self.spent.remove(&body);
            self.repositioned.remove(&body);
            self.new_enemy_interrupts.remove(&body);
            self.move_points_events.remove(&body);
            self.fire_refused.remove(&body);
            self.forget_from_order(body);
            if self.panic_player.assigned() == Some(body) {
                self.panic_player.busy(false);
            }
        }
        // F2.1: приём событий «кончились мувпоинты» для КАЖДОГО тела — движение могло
        // доиграть на последнем очке, пока его владелец ждал завершения курсора. Доставка
        // в машину — курсорному телу в кадре (см. tick).
        for &body in bodies {
            if world.take_move_points_interrupt(body) {
                self.move_points_events.insert(body);
            }
        }
        // Доставка прерываний ходьбы: ретейк снимает «отходил» и возвращает курсор.
        for &body in bodies {
            if world.take_walk_interrupt(body).is_some() {
                self.spent.remove(&body);
                self.new_enemy_interrupts.insert(body);
                if let Some(index) = self.order.iter().position(|&child| child == body) {
                    if index < self.cursor {
                        // Ход вернули телу, курсор уже ушедшему дальше, — как у движка,
                        // где ходящее тело не перестаёт быть курсорным. Сознательное
                        // исключение из «курсор не откатывается»: откат — не регулярный
                        // выбор, а движковый ретейк (код 5).
                        self.cursor = index;
                    }
                }
            }
        }
        // tick(NULL) некурсорных — сброс фазы диспетчера (`sub_5B8750(this, NULL)`).
        for (index, &body) in self.order.iter().enumerate() {
            if index != self.cursor {
                if let Some(node) = self.nodes.get_mut(&body) {
                    node.tick_null();
                }
            }
        }
    }

    /// M9: one pass of `thinkPatrol`'s patrol half (`sub_5A13D0`'s tail, read in full).
    ///
    /// The engine's order, which this follows literally:
    ///
    /// ```text
    /// if (позиция == заданная точка) {            // "дошел до заданной точки - выбирает новую"
    ///     набор = pass field тела                  // bounded by move points -- MPLimitDrv
    ///     if (набор пуст) -> "мне некуда ходить!!!", +12 = 3, ход окончен НА МЕСТЕ
    ///     заданная точка = РАВНОМЕРНО СЛУЧАЙНЫЙ элемент набора
    /// }
    /// // "идем в заданную точку" -- falls through, so the freshly drawn point is walked to
    /// // in the SAME pass
    /// маршрут = путь к заданной точке
    /// if (маршрут пуст) заданная точка = позиция   // unreachable: put it back, do NOT end the turn
    /// else queue MoveActivity
    /// ```
    ///
    /// The point lives in the node across turns, which is the difference that matters: before M9
    /// this port drew a fresh random point EVERY turn, so bodies wandered the map at random instead
    /// of walking to one place and then choosing again.
    ///
    /// Returns whether a walk was actually queued.
    fn patrol_step(&mut self, body: usize, world: &mut dyn AiWorld) -> bool {
        // Only patrolling bodies reach here, and none of them is ever an `assault` row, so the
        // fixed leaf is the right default -- see the `patrols` guard in `tick`.
        let stored = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Fixed(LeafNode::new()))
        {
            Node::Fixed(node) => node.patrol_target(),
            // KDR-131 волна C: у `PatrolEnemyNode` та же пара `+80/+84` — и она же его
            // точка сбора/погони; ходячую ногу оба класса делят здесь.
            Node::Patrol(node) => node.patrol_target(),
            Node::Assault(_)
            | Node::Civilian(_)
            | Node::Bot(_)
            | Node::Bus(_)
            | Node::Alarmist(_) => None,
        };
        let here = world.body_hex(body);

        // `None` covers both the constructor's zeroed point and the reset below; either way the
        // body is not standing on a point it is walking to, so it draws.
        let target = match stored {
            Some(point) if Some(point) != here => point,
            // Arrived, or nothing stored yet: draw. `None` back is "мне некуда ходить!!!" -- the
            // turn ends where the body stands, and the stored point is left alone.
            _ => {
                let Some(drawn) = world.patrol_draw(body) else {
                    return false;
                };
                drawn
            }
        };

        let walked = world.patrol_walk(body, target);
        match self.nodes.get_mut(&body) {
            Some(Node::Fixed(node)) => {
                // An empty route clears the point: the original writes the body's own position
                // into `+80/+84`, which is exactly "arrived", so the next pass draws again.
                node.set_patrol_target(walked.then_some(target));
            }
            // KDR-131 волна C: у патруля тот же контракт той же пары `+80/+84`.
            Some(Node::Patrol(node)) => node.set_patrol_target(walked.then_some(target)),
            Some(Node::Assault(_))
            | Some(Node::Civilian(_))
            | Some(Node::Bot(_))
            | Some(Node::Bus(_))
            | Some(Node::Alarmist(_))
            | None => {}
        }
        walked
    }

    /// M12 (P1-12): one frame of a `CivilianNode` -- `sub_59A760`, the whole eleven-state machine.
    ///
    /// This REPLACES the "walk to a stored point, draw a new one on arrival" stand-in the port
    /// used to give a civilian, which was the patrol leg with a different draw bolted on. The two
    /// nodes have nothing in common: `PatrolEnemyNode` keeps its point in a field and re-routes to
    /// it every turn, `CivilianNode` asks a `CheckPoints` object, retries up to six times with
    /// fresh points inside ONE tick, and has eight other states besides the walking one.
    ///
    /// The body is declared played out only when the node itself says so (`*a2 = 1`, its case
    /// `1`), the same as for the two combat classes. Before this every civilian got exactly one
    /// action per turn whatever it had left, which no node of the engine does.
    fn civilian_step(&mut self, body: usize, world: &mut dyn AiWorld) -> Option<Act> {
        let in_combat = world.in_combat();
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Civilian(CivilianNode::new()))
        {
            Node::Civilian(node) => node,
            // The body already carries a combat leaf -- it was classified as an enemy earlier this
            // turn and `sense` has changed its mind. Left alone rather than silently re-classed.
            Node::Fixed(_)
            | Node::Assault(_)
            | Node::Patrol(_)
            | Node::Bot(_)
            | Node::Bus(_)
            | Node::Alarmist(_) => return None,
        };
        let mut bound = CivilianBody { world, body };
        // The activity slot: `AiSide::tick` only ever picks a body whose previous action has
        // finished, so the engine's `+64` preamble is already false by construction here.
        let ticked = node.tick(&mut bound, false, in_combat);
        let acted = node.last_act();
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        acted.map(|act| match act {
            CivilianAct::Walk => Act::Patrol { body },
            CivilianAct::Turn => Act::CivilianTurn { body },
            CivilianAct::Shoot(target) => Act::Fire { body, target },
            // KDR-131 волна D: ствол в руки — мировой эффект уже случился в шве.
            CivilianAct::TakeWeapon => Act::TakeWeapon { body, taken: true },
        })
    }

    /// M12 (P1-14): the panic gate every peaceful node opens its turn with -- `sub_5AD060`
    /// followed by `sub_5AD010`.
    ///
    /// Returns whether the gate HOLDS: `true` and the node must not think this frame, because the
    /// body's panic reaction owns the turn. For a body in `normal` it is free, which is the case
    /// that runs in this port today -- see [`PanicPlayer`] for the seam that would change that.
    ///
    /// `assign` says whether this frame is the turn's first one; the engine only calls
    /// `sub_5AD060` then, and calls `sub_5AD010` on every frame of the wait.
    ///
    /// ⭐ KDR-35: on `assign` the STATE ITSELF is re-rolled here, through
    /// [`AiWorld::refresh_panic`] -- that is what `sub_5AD060` does (`sub_5AD200` evaluates the
    /// body's own selector before parking it in the singleton). The port's former second door --
    /// rolling panic on a hit, «Блок F-b» -- is gone by the owner's decision of 2026-09-09:
    /// the original evaluates panic ONLY at the turn's start. The forced-shock flag (`+36`)
    /// survives the move: it lives on the selector and is consumed by the first evaluation.
    fn panic_gate(&mut self, body: usize, assign: bool, world: &mut dyn AiWorld) -> bool {
        if assign {
            let state = world.refresh_panic(body).unwrap_or(PanicState::Normal);
            self.panic_player.assign(body, state);
        }
        self.panic_player.busy(world.panic_reaction_playing(body))
    }

    /// M12 (P1-14): one frame of a bot node -- `sub_59A520` / `sub_59AC10` / `sub_59AAE0`.
    ///
    /// The mood comes from the caller's snapshot rather than a fresh `sense`: nothing between the
    /// snapshot and here can change it, and `sense` runs a vision trace per body.
    fn bot_step(&mut self, body: usize, kind: BotKind, world: &mut dyn AiWorld) -> Option<Act> {
        let in_combat = world.in_combat();
        // `sub_598390`: a `t_bot` learns where it lives the moment its node is built, and the zone
        // is a disc around that cell for the rest of the level.
        let home = world.bot_home_cell(body);
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Bot(BotNode::new(kind)))
        {
            Node::Bot(node) => node,
            // Already carrying another class: `sense` has changed its mind about this body. Left
            // alone rather than silently re-classed, exactly as `civilian_step` does.
            _ => return None,
        };
        if let Some(home) = home {
            node.set_home(home);
        }
        let fresh = node.phase() == super::ai_bot::BotPhase::Fresh;
        let holds = self.panic_gate(body, fresh, world);
        let Some(Node::Bot(node)) = self.nodes.get_mut(&body) else {
            return None;
        };
        let mut bound = BotBody { world, body };
        let ticked = node.tick(&mut bound, false, in_combat, holds);
        let acted = node.last_act();
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        acted.map(|act| match act {
            // The same `MoveActivity` report a patrol leg and a civilian walk make; the classes are
            // told apart by the node, not by the act.
            BotAct::Walk => Act::Patrol { body },
            BotAct::Repair => Act::Repair { body },
        })
    }

    /// M12 (P1-14): one frame of a `BusNode` -- `sub_59A660`.
    fn bus_step(&mut self, body: usize, world: &mut dyn AiWorld) -> Option<Act> {
        let in_combat = world.in_combat();
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Bus(BusNode::new()))
        {
            Node::Bus(node) => node,
            _ => return None,
        };
        // No panic gate: `BusNode` is one of the two classes that never calls `sub_5AD060`.
        let mut bound = BusBody { world, body };
        let ticked = node.tick(&mut bound, false, in_combat);
        let acted = node.last_act();
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        acted.map(|act| match act {
            BusAct::Drive | BusAct::Enter => Act::Patrol { body },
            BusAct::DropPassengers => Act::DropPassengers { body },
        })
    }

    /// M12 (P1-14): one frame of an `AlarmistNode` -- `sub_59C6C0`.
    ///
    /// The node has no act of its own; what it produces is a forced `shock` on its own body, and
    /// the visible consequence is [`Act::Frozen`] -- which is what a shocked body does here, and
    /// what `ShockBehaviour` does in the engine.
    fn alarmist_step(&mut self, body: usize, world: &mut dyn AiWorld) -> Option<Act> {
        let in_combat = world.in_combat();
        let node = match self
            .nodes
            .entry(body)
            .or_insert_with(|| Node::Alarmist(AlarmistNode::new()))
        {
            Node::Alarmist(node) => node,
            _ => return None,
        };
        // The hand-over is reported OUT of the node, because the singleton it writes to belongs to
        // the side; the mood is read after the tick, since the tick is what forces it.
        let (ticked, assign) = {
            let mut bound = AlarmistBody {
                world: &mut *world,
                body,
            };
            node.tick(&mut bound, in_combat, false)
        };
        // ...and `sub_5AD060` runs after the forced-shock byte, on purpose: the flag the tick
        // above set lives on the selector, and `panic_gate`'s evaluation consumes it first
        // (`sub_5834E0`'s opening branch).
        let holds = self.panic_gate(body, assign, world);
        if holds {
            // `sub_5AD010` answered "still playing": the node's own gate would have returned 0.0
            // and held the turn. Nothing in this port can produce that answer today.
            return None;
        }
        if ticked.turn_spent {
            self.spent.insert(body);
        }
        Some(Act::Frozen { body })
    }

    /// M11: `thinkPursuit`'s "идем в заданную точку" -- one leg of a chase.
    ///
    /// The route is built to the cell stored on the node (`+72/+76`), the same way a patrol leg
    /// routes to its stored point, because in the engine both are `sub_55C2E0` plus a
    /// `MoveActivity`. An empty route is the engine's own `*(this+72/76) = own position` case: the
    /// node forgets the cell so the next pass reads "arrived" and gives up.
    fn pursuit_step(&mut self, body: usize, world: &mut dyn AiWorld) -> Option<usize> {
        let Some(Node::Assault(node)) = self.nodes.get(&body) else {
            return None;
        };
        let cell = node.remembered_enemy()?;
        if world.body_hex(body) == Some(cell) {
            return None;
        }
        let walked = world.patrol_walk(body, cell);
        if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
            if !walked {
                node.set_remembered_enemy(None);
            }
        }
        walked.then_some(cell)
    }

    /// The attack chain, which is NOT the same for the two leaf classes.
    ///
    /// Both start by turning onto the target and then shooting -- `sub_59CEB0` and `sub_5A5B10`
    /// both test the angle before anything else. What differs is the WALK, and M12 made the
    /// difference the engine's rather than this port's:
    ///
    /// | class | walk | engine |
    /// |---|---|---|
    /// | `FixedEnemyNode` | to the cell `FixedHexComparator` picked, ONCE at the top of the turn, BEFORE turning or firing | `sub_59CEB0`'s `*(this+12) == 1` block -- "выбираем лучшую точку и идем в нее" |
    /// | `AssaultEnemyNode` | at the target, after failing to fire | interrupt code `1` -- "подойдем поближе" |
    ///
    /// ⚠️ **The fixed class no longer approaches at all**, and that is a removal, not an omission:
    /// `sub_59CEB0` has exactly two routing calls (`0x0059d353 call 0x55c2e0` and its
    /// `0x0059d36a call 0x5b81b0`), both inside the comparator block, and its own code-`1` branch
    /// (`0x0059d324` is not reached from it) never routes. The straight-at-the-target walk this
    /// port used to give it was invented.
    /// M12 (P1-11): which `*HexComparator` this body picks its firing cell with -- the node -> class
    /// map of `docs/audit/recon-hex-comparators.md` §7, read off the vtables and the call graph.
    ///
    /// | node class | `ai.txt` | comparator | its candidate set |
    /// |---|---|---|---|
    /// | `FixedEnemyNode` `0x695BA0` | `fixed` | **two, one per site** -- see below | the cached post disc, `sub_59C760` |
    /// | `FixedTechEnemyNode` `0x696E78` | `fixedtech` | **none at all** | — |
    /// | `PatrolEnemyNode` `0x6960B8` | `patrol` | [`HexComparatorKind::Patrol`] | `sub_59FD00`: a disc on the CURRENT cell, radius [`crate::logic::ai_node::walk_candidate_radius`] |
    /// | `PatrolTechEnemyNode` `0x69709C` | `patroltech` | [`HexComparatorKind::WalkingTech`] | `sub_5A9000` &co, the same disc |
    /// | `AssaultTechEnemyNode` `0x6974AC` | `assaulttech` | [`HexComparatorKind::WalkingTech`] | `sub_5A5730`, whose prologue repeats `sub_59FD00`'s byte for byte |
    ///
    /// **`FixedTechEnemyNode` is a measured negative, not an omission**: it is the one enemy class
    /// with NO caller of the reducer `sub_5B48A0` anywhere in it. Stationary armour does not choose
    /// a firing cell, because it does not drive.
    ///
    /// # The stationary leaf chooses a cell in TWO places, with TWO comparators
    ///
    /// | site | when | constructor | kind |
    /// |---|---|---|---|
    /// | `sub_59D950` `thinkBase` | the turn a target first appears -- `from_base` | `sub_5B30D0` / `sub_5B30F0` | [`LeafNode::comparator_kind`] |
    /// | `sub_59CEB0` `thinkAttack` | any later turn, its `*(this+12) == 1` block | `sub_5B30F0` **always** | [`HexComparatorKind::Fixed`] |
    ///
    /// Missing that split is not theoretical: letting a `fixed` body always rate cells like an
    /// assault one sends every guard charging instead of shooting, because `thinkAttack`'s site
    /// provably builds `sub_5B30F0`.
    ///
    /// `thinkBase` also only reaches its comparator **when the body cannot engage from where it
    /// stands** -- `if (sub_5B6130(enemy, me) != 0) { state = 2; phase = 2; return; }`, a body that
    /// can already hit goes straight to `thinkAttack` without picking any cell. That is
    /// [`Sensed::target_in_weapon_range`] here, whose own doc records how much less it asks than
    /// the engine does.
    ///
    /// # KDR-108: the walking classes are asked WITHOUT the `sub_5B6130` gate
    ///
    /// Until this task the patrol branch answered `None` for a body that could already shoot --
    /// the gate applied "because this port runs ONE leaf machine". `PatrolEnemyNode`'s own machine
    /// has since been read whole, and the gate is not in it:
    ///
    /// * `sub_59FD00` (the patrol pick-a-firing-cell, read whole, 969 bytes) contains no call of
    ///   `sub_5B6130` at all -- flood, budget disc around the CURRENT cell, keep reachable,
    ///   reduce with `sub_5B31A0`, queue the walk if the winner is not the body's own cell;
    /// * `sub_5A13D0` (`thinkPatrol`, state 0) calls it directly on the spotting turn: after
    ///   `|P|thinkPatrol: я увидел врага!` (`0x696124`) and the `sub_596A40(..., 22.0)` broadcast
    ///   it writes `*(this+40) = 1; *(this+12) = 2;` and falls into `sub_59FD00`;
    /// * `sub_5A00D0` (`thinkAttack`, state 1) calls it in the `*(this+12) == 1` block under
    ///   `|P|thinkAttack: выбираем лучшую точку и идем в нее` (`0x696318`) -- and the phase-1
    ///   block re-opens EVERY turn, so the re-pick is a per-turn habit, not a one-off.
    ///
    /// The gate's only caller in the whole image remains `sub_59D950`, the STATIONARY leaf's
    /// `thinkBase` (`tools/recon_query.py callers sub_5B6130`), and the fixed branch below keeps
    /// it. So the split the port used to fear -- "a different pipeline for a different class" --
    /// is real, and it is exactly the one expressed here: the fixed leaf asks `sub_5B6130` on its
    /// `from_base` turn, the walking classes never ask it.
    ///
    /// # P1-17: `Patrol` and `WalkingTech` are wired, and `fixedtech` still is not
    ///
    /// Their PREDICATES were ported and disassembler-proved at P1-11
    /// ([`HexComparator::patrol_prefers`], [`HexComparator::walking_tech_prefers`]) and then sat
    /// unreachable, because their CANDIDATE SET was believed undecodable. It is not:
    /// `docs/audit/recon-patrol-radius.md` read `sub_59FD00`'s prologue and `sub_5B56C0` in
    /// instructions and found **no angular arithmetic and no radius constant at all** -- the disc is
    /// [`crate::logic::ai_node::candidate_disc`] around the body's CURRENT cell, and its radius is
    /// the walking budget left after a fixed reserve
    /// ([`crate::logic::ai_node::walk_candidate_radius`]).
    ///
    /// **That reserve is the whole of the regression this used to carry.** With the naive
    /// `MP / mp_per_hex`, `h_house`'s `specops` (a `patrol` row that shoots the player from 18.4
    /// units) walked twenty hexes AWAY, because out of weapon range the patrol predicate prefers the
    /// cell FARTHEST from the target. The engine subtracts a full sweep (`8` MP on shipped data), a
    /// pose change (`7`) and one shot BEFORE dividing, which is what keeps a patrolling body in the
    /// fight. Pinned by `level::scene`'s own regression test, not by inspection.
    ///
    /// `fixedtech` (`!patrols && tech`) stays `None`, and that is a MEASURED negative rather than a
    /// gap: `FixedTechEnemyNode` is the one enemy class with no caller of the reducer `sub_5B48A0`
    /// anywhere in it. Stationary armour does not drive.
    ///
    /// The two sets of `sub_59D950`'s own branch: the body's OWN vision found the enemy ->
    /// [`HexComparatorKind::Assault`]; otherwise the GROUP's set (`sub_5B4AC0`) did ->
    /// [`HexComparatorKind::Fixed`]. KDR-7 (N3) wired the second: the group's answer now feeds a
    /// real target ([`Sensed::group_spotted_enemy`]), so `target` is `Some` here by construction
    /// (`attack_chain` returns early otherwise) and the split is exactly "me or the group".
    #[must_use]
    fn comparator_for(sensed: &Sensed, from_base: bool) -> Option<HexComparatorKind> {
        // KDR-108. The two walking classes come first because they are decided by the BODY, not by
        // which of the stationary leaf's two sites is asking -- and because the engine's patrol
        // path has no in-range gate anywhere on it (the three `sub_59FD00` call sites above).
        if sensed.patrols {
            // `patrol` -> `sub_5B31A0`; `patroltech` -> `sub_5B31C0`. Both centre their disc on the
            // body's current cell (`sub_59FD00` for the first, `sub_5A9000` &co for the second).
            return Some(if sensed.tech {
                HexComparatorKind::WalkingTech
            } else {
                HexComparatorKind::Patrol
            });
        }
        if sensed.tech {
            // `fixedtech` -- no reducer call site anywhere in the class.
            return None;
        }
        if !from_base {
            // `sub_59CEB0`'s own block: `sub_5B30F0`, with no branch and no gate.
            return Some(HexComparatorKind::Fixed);
        }
        if sensed.target_in_weapon_range {
            // `sub_5B6130` said yes -- no cell is chosen at all this turn.
            return None;
        }
        // KDR-7 (N3): the two sets of `sub_59D950`'s branch, see this method's doc.
        Some(LeafNode::comparator_kind(!sensed.group_spotted_enemy))
    }

    fn attack_chain(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        sensed: &Sensed,
        from_base: bool,
    ) -> Option<Act> {
        let target = sensed.target?;

        // The fixed class chooses where to stand FIRST, and only once per turn. On `false` the
        // winner was the cell it already occupies, and the engine falls straight through to the
        // turn-and-shoot half in the same pass -- so this does too.
        //
        // M12 (P1-11): WHICH comparator does the choosing is the difference between the classes --
        // see `comparator_for`. `None` is `FixedTechEnemyNode`, which never chooses at all.
        let kind = if sensed.assault {
            // KDR-131 волна A: у штурмового класса выбор клетки делает `sub_5A5730` —
            // [`AiWorld::firing_cell`] ниже; через `reposition` он не ходит.
            None
        } else {
            Self::comparator_for(sensed, from_base)
        };
        // The turn's ONE opportunity is consumed whichever way the branch went, because both of the
        // engine's sites write the phase field: `thinkBase` sets `2` on the "I can hit from here"
        // path too (`0x59D0xx`), which is what stops `thinkAttack`'s own block running in the same
        // turn. So the insert happens even when no cell is chosen.
        let first_pass = self.repositioned.insert(body);
        if let Some(kind) = kind {
            if first_pass && world.reposition(body, target, kind) {
                return Some(Act::Reposition { body, target });
            }
        }

        // KDR-131 волна A: `sub_5A5730` — «взять цель» штурмового класса. Тело функции:
        // state=2/phase=2 в САМОМ ВЕРХУ (это делает `tick_fixed`), затем резерв очков хода
        // (лестница {0→2→1} внутри [`AiWorld::firing_cell`]), диск вокруг СЕБЯ, редукция,
        // лучший AssaultHex-компаратором. ПОБЕДИТЕЛЬ ПИШЕТСЯ В ПАРУ CHASE-ПОЛЕЙ `+72/+76`
        // (та же клетка погони!), и только если он не своя клетка — маршрут `0x3A7` и
        // `return 1`. Победитель == своя клетка → `0`, вызывающий падает к триггерам/выстрелу
        // тем же кадром — как и здесь, провалом в поворот-выстрел ниже.
        if sensed.assault && first_pass {
            if let Some(cell) = world.firing_cell(body, target) {
                if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                    node.set_remembered_enemy(Some(cell));
                }
                if world.body_hex(body) != Some(cell) && world.patrol_walk(body, cell) {
                    return Some(Act::Reposition { body, target });
                }
            }
        }

        // M8.3: THE ANGLE COMES FIRST. `thinkAttack` tests `fabs(wanted - facing)` against
        // `AIM_EPSILON` before anything else and, when it fails, queues a `RotateActivity` rather
        // than a shot (`sub_59CEB0`'s `sub_5B81F0(..., 0x87)` branch). Before this the port fired
        // regardless of where the body was looking.
        if !sensed.turned_onto_target && world.turn_toward(body, target) {
            return Some(Act::Turn { body, target });
        }
        // KDR-131 хвост: осанка штурмовика по ЗДОРОВЬЮ (`sub_5A5B10`, `[ДИЗ 0x5A627F]`) —
        // `sub_510BE0` (доля здоровья) против 0.6: здоров → `sub_5B6D80` (встать, если
        // сидит), ранен → `sub_5B6D30` (сесть, если стоит); no-op в нужной стойке, отказ
        // цены решением не мешает (возвращаемое значение движок игнорирует). Стоит ПОСЛЕ
        // доворота и до оружия/гранаты/выстрела — как в теле; у `assaulttech` (тело
        // `sub_5AB170`) этой строки нет, как и гранатной ветки ниже. Дошёл сюда только
        // «прицелившийся» проход — как у движка, где ветка кода 1 («подойдем поближе»)
        // выходит раньше проверки угла.
        if sensed.assault && !sensed.assault_tech && sensed.aimed_at_target {
            let _ = world.stance_by_health(body);
        }
        // KDR-131 волна D: гранатная ветка thinkAttack (`5A5B10:375-475`) — между доворотом
        // и выстрелом, в порядке тела. Гейт с побочками (`sub_5B7900` ПЕРЕКЛЮЧАЕТ руки,
        // `sub_5B77E0(AssaultWC)` ставит штурмовое оружие) живёт в шве; `true` — бросаем:
        // следующий `fire` уходит в ThrowActivity через активный предмет. Отказ броска
        // (`sub_5B71A0 == 0`, в т.ч. «небезопасно» `sub_5B5E50` внутри) — `*(this+12) = 3`:
        // ход сдан (у оригинала ветка НЕ падает к выстрелу). Провал ГЕЙТА — наоборот,
        // честное падение к выстрелу тем же кадром (`false` шва). KDR-131 хвост: тело
        // `sub_5A5B10` — только у `assault`; у `assaulttech` атаки `sub_5AB170` гранатного
        // гейта нет вовсе (ни одного `sub_5B7900` в callee).
        if sensed.assault && !sensed.assault_tech && world.arm_grenade(body, target) {
            if world.fire(body, target) {
                return Some(Act::Fire { body, target });
            }
            // Отказ броска (`sub_5B71A0 == 0`) — фаза 3: ход сдан.
            self.spent.insert(body);
            return Some(Act::GaveUp { body });
        }
        // KDR-131 хвост (B6): `Fixed::thinkAttack` (`sub_59CEB0`, default-ветка) САДИТСЯ перед
        // выстрелом — `sub_5B6D30` сразу после пройденной проверки угла, перед `sub_5B6CA0`/
        // `sub_5B71A0`. «Стреляет сидя» — штатное поведение класса; no-op, если уже сидит;
        // отказ по MP выстрелу не мешает. У Patrol (`sub_5A00D0`) и техники этих вызовов нет.
        if sensed.aimed_at_target && !sensed.assault && !sensed.patrols && !sensed.tech {
            let _ = world.sit_down(body);
        }
        if sensed.aimed_at_target && world.fire(body, target) {
            return Some(Act::Fire { body, target });
        }
        // ⭐ KDR-113 (b): отказ ВЫСТРЕЛА. У оригинала доживший до фабрики выстрел не
        // отказывает (см. доку [`Sensed::aimed_at_target`] в scene); здесь мир ещё может —
        // чужое не-враждебное тело на линии, соревновавшийся расход очков. Прежнее падение
        // к `None` крутило кадр впустую до сторожа бюджета, а ход за ходом складывалось в
        // живой цикл «отход — подход — отход». Теперь: первый отказ — честное падение к
        // «подойдем поближе» ниже; повторный отказ В ТОМ ЖЕ ХОДУ — ход сдан.
        if sensed.aimed_at_target && !self.fire_refused.insert(body) {
            self.spent.insert(body);
            return Some(Act::GaveUp { body });
        }
        // KDR-131 волна C: «подойдем поближе» с half-route (`sub_530FD0`) — у ШТУРМОВИКА и
        // ПАТРУЛЯ (callers `sub_530FD0`: `5A5B10`, `5A00D0`, `5A9000`, `5AB170`); фиксированный
        // лист маршрута в коде 1 не строит вовсе.
        if (sensed.assault || sensed.patrols)
            && sensed.route_to_target
            && world.approach(body, target)
        {
            return Some(Act::Approach { body, target });
        }
        // KDR-131: "нет линии огня - добавляем врага в список игнорирования". THIS is where the
        // target goes into the node's ignore list -- the engine's `sub_576700` pushes the ENTITY,
        // and only this function knows it as a number -- and `tick_attack`'s interrupt-`1` arm
        // has already confirmed a next target exists (`Inputs::next_target`). The frame reports a
        // RETARGET rather than a give-up: the node stays in `Attack` and fires at the re-focused
        // target on a later frame.
        if !sensed.aimed_at_target && sensed.turned_onto_target && sensed.next_target.is_some() {
            match self.nodes.get_mut(&body) {
                Some(Node::Fixed(node)) => node.push_ignored(target),
                Some(Node::Assault(node)) => node.push_ignored(target),
                _ => {}
            }
            return Some(Act::Retarget {
                body,
                ignored: target,
            });
        }
        // KDR-147/D6: да-ветка `sub_5B60F0` (аудит §2.1) — узел решил «сидит: встать и
        // повторить попытку», очистил ignore и держит `phase = 2`; мир выполняет само вставание
        // (`sub_5B6D80`) действием кадра. Отказ мира — честный [`Act::GaveUp`] через `None`
        // ниже, чтобы сидячее тело не крутило кадр впустую.
        if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
            if node.take_stand_up_request().is_some() {
                if world.stand_up(body) {
                    return Some(Act::StandUp { body });
                }
                return None;
            }
        }
        // ⭐ KDR-113 (b): подход недоступен (маршрут пуст или тело уже вплотную), ретаргета
        // нет — прежний `None` держал `phase = Working` до сторожа бюджета кадра и складывал
        // ход за ходом в живой цикл «топчется туда-сюда». Честный конец: узел переиграет
        // попытку со свежего хода.
        self.spent.insert(body);
        Some(Act::GaveUp { body })
    }

    /// The body of the state the node is in -- this port's own minimum, see the module doc.
    fn act(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        state: NodeState,
        sensed: &Sensed,
        from_base: bool,
    ) -> Option<Act> {
        // M12 (P1-14): ...except for an ALARMIST, whose node runs before the mood is consulted --
        // because its node is what SETS the mood. `sub_59C6C0` writes the forced-shock byte at the
        // top of its body, ahead of its own panic gate; letting the mood arm below answer first
        // would make the class panic exactly once and then never think again. See
        // [`super::ai_civil`] and `tick`'s matching exemption.
        if let Some(CivilianBehaviour::Alarmist) = sensed.civilian {
            return self.alarmist_step(body, world);
        }

        // M7.3: the mood comes first, because in the original it is a different driver entirely.
        match sensed.mood {
            Mood::Frozen => return Some(Act::Frozen { body }),
            Mood::Fleeing => {
                return match sensed.target {
                    Some(from) if world.flee(body, from) => Some(Act::Flee { body, from }),
                    // Nowhere to run, or nothing to run from: the body loses its turn rather than
                    // standing there being asked again every frame.
                    _ => {
                        self.spent.insert(body);
                        Some(Act::GaveUp { body })
                    }
                };
            }
            // Berserk reaches the same act as a calm body -- see `Mood`'s own doc.
            Mood::Normal | Mood::Berserk => {}
        }

        // M9: a civilian never reaches either combat state machine -- see the `civilian` arm in
        // `tick`. M12 (P1-12): it reaches its OWN, which is where its whole turn happens.
        match sensed.civilian {
            Some(CivilianBehaviour::Wanders { .. }) => return self.civilian_step(body, world),
            // M12 (P1-14): each of the three new classes runs its whole turn here, for the same
            // reason the civilian one does.
            Some(CivilianBehaviour::Bot { kind }) => {
                return self.bot_step(body, kind, world);
            }
            Some(CivilianBehaviour::Bus) => return self.bus_step(body, world),
            // Handled above, ahead of the mood dispatch.
            Some(CivilianBehaviour::Alarmist) => return self.alarmist_step(body, world),
            // KDR-131 волна D: `Indifferent` свой ход сдаёт В ТИКЕ (panic-гейт `sub_59AA50`),
            // актора он не становится; ветка — страховка на случай будущей проводки.
            Some(CivilianBehaviour::Indifferent) => {
                self.spent.insert(body);
                return Some(Act::GaveUp { body });
            }
            Some(CivilianBehaviour::Still) | None => {}
        }

        // M8.5: the look-round sweep is THREE RotateActivity legs, not an idle counter.
        //
        // Before this, `LookRound` fell into the give-up arm and returned `None` without marking
        // the body spent, so a body that entered the sweep just sat there: its counter only moved
        // on frames when nobody else was walking, and a live run stalled fifteen bodies in this
        // state until the frame budget cut the turn off.
        //
        // The leg is the node's own counter AFTER this frame's tick, which lines up with the
        // engine: `thinkBase`/`thinkFixed` queues the first leg on the way in, so leg `0` is the
        // entry turn, `1` and `2` are queued by the sweep itself, and reading `2` ends it.
        if matches!(
            state,
            NodeState::Fixed(State::LookRound) | NodeState::Assault(AssaultState::LookRound)
        ) {
            let leg = match self.nodes.get(&body) {
                Some(Node::Fixed(node)) => node.look_step(),
                Some(Node::Assault(node)) => node.look_step(),
                // KDR-131 волна C: у `PatrolEnemyNode` look-round нет вовсе — сюда он не
                // доходит по построению (guards выше), счётчик читать не у кого.
                Some(Node::Patrol(_)) => 0,
                // No civilian node has a look-round state at all -- the guard above cannot select
                // one, and a `CivilianNode` that somehow got here has no sweep counter to read.
                Some(Node::Civilian(_) | Node::Bot(_) | Node::Bus(_) | Node::Alarmist(_))
                | None => 0,
            };
            if world.sweep_turn(body, leg) {
                return Some(Act::Sweep { body, leg });
            }
            // Nowhere to turn: end the turn rather than hold it.
            self.spent.insert(body);
            return Some(Act::GaveUp { body });
        }

        let acted = match state {
            NodeState::Fixed(state) => match state {
                State::Attack => self.attack_chain(world, body, sensed, from_base),
                // KDR-131: `sub_5B8230`, the shared item walk. Arrival calls `sub_5B64B0`
                // ("возьмем, если сможем") and moves the node on to `Return2Base` either way --
                // exactly what the helper's dispatcher does on its `return 0`.
                State::KitTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Fixed(node)) => node.kit_target(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) if world.body_hex(body) == Some(cell) => {
                            let taken = world.take_kit(body, cell);
                            if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                                node.set_state(State::Return2Base);
                                node.set_kit_target(None);
                            }
                            return Some(Act::TakeKit { body, taken });
                        }
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            // An empty route: the original's helper returns 0 and the DISPATCHER
                            // writes state 3 (`Return2Base`) for this body -- staying in KitTake
                            // would spin GaveUp forever, because only `sub_machine_finished`
                            // leaves it and this port drives that from the take itself.
                            if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                                node.set_kit_target(None);
                                node.set_state(State::Return2Base);
                            }
                            None
                        }
                        None => None,
                    }
                }
                // M7.7: a patrolling body walks a leg of its patrol; anything else in these states
                // ends on its own (`tick_base`'s retry branch, `tick_look_round`'s step counter).
                State::Base if sensed.patrols && sensed.target.is_none() => {
                    let walked = self.patrol_step(body, world);
                    // Either way this body's turn is over: it either walked toward its point or has
                    // nowhere to walk to, and asking it again every frame would hold the turn open.
                    self.spent.insert(body);
                    return walked.then_some(Act::Patrol { body });
                }
                // KDR-131 волна A: `thinkReturn2Base` ожив — спавн-клетка приходит из мира
                // ([`AiWorld::spawn_hex`], `PopulationPlacement::spawn_hex`), ходьба домой —
                // тот же маршрут+MoveActivity (`0x227`), каким ходит патруль. «Маршрут пуст»
                // — тело доигрывает ход; random-из-диска базы (`sub_5B54A0`) не
                // воспроизводим и остаётся задокументированной разницей.
                //
                // KDR-131 волна C: у ТЕХНИКИ тот же state 2 — `sub_5A8910`, возврат
                // НАПРАВЛЕНИЯ: доворот на курс расстановки, а не путь на клетку. Тело не
                // ходит, поэтому `at_home` у него всегда true — раньше состояние мгновенно
                // сваливалось в Base и разворот не играл вовсе.
                State::Return2Base if sensed.tech => {
                    // Arm принимает обе tech-строки листа: `fixedtech` — по контракту §2.4,
                    // `patroltech` — у которого состояния возврата в таблице нет вовсе
                    // (§2.5), и разворот на курс для него честнее прежней ходьбы «домой»
                    // через карту. Курс восстановлен — Base, дальше патруль.
                    if sensed.at_spawn_heading {
                        // Курс восстановлен: тик следующим проходом снимет узел в Base.
                        return None;
                    }
                    let heading = world.spawn_facing(body)?;
                    if world.turn_to_heading(body, heading) {
                        return Some(Act::ReturnHeading { body });
                    }
                    None
                }
                State::Return2Base => {
                    let home = world.spawn_hex(body)?;
                    if world.body_hex(body) == Some(home) {
                        // На месте: `tick_return_to_base` следующим проходом снимет узел
                        // в `Base` (at_home из мира).
                        return None;
                    }
                    if world.patrol_walk(body, home) {
                        return Some(Act::Patrol { body });
                    }
                    // Пустой маршрут — «в диске базы» у движка; здесь честный конец хода.
                    self.spent.insert(body);
                    Some(Act::GaveUp { body })
                }
                State::Base => return None,
                // KDR-131 волна A: ходьба к запасённой клетке предмета и `sub_5B8460` на ней.
                // Без запаса (мир не ответил `weapon_site`) тело по-прежнему доигрывает ход —
                // но теперь это случай «оружия нигде нет», а не вечная дыра.
                State::WeaponSearch | State::WeaponTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Fixed(node)) => node.kit_target(),
                        _ => None,
                    };
                    let Some(cell) = cell else {
                        // Оружия нигде нет: тело доигрывает ход — прежняя честная дыра,
                        // теперь с понятной причиной (мир ответил «предметов нет»).
                        self.spent.insert(body);
                        return Some(Act::GaveUp { body });
                    };
                    if world.body_hex(body) == Some(cell) {
                        // Прибытие: полный хвост `sub_5B8460` (подбор 1.5, граната,
                        // экипировка, нормализация ≤2) — в мире. Его ответ — всегда 1
                        // при состоявшемся прибытии; узел уходит домой ("взял, домой")
                        // независимо от того, прошёл ли ствол компаратору.
                        let taken = world.take_weapon_at(body, cell);
                        if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                            node.set_state(State::Return2Base);
                            node.set_kit_target(None);
                        }
                        return Some(Act::TakeWeapon { body, taken });
                    }
                    if world.patrol_walk(body, cell) {
                        return Some(Act::Patrol { body });
                    }
                    // Маршрута нет: `sub_59F030`/`sub_5A30A0` отвечают «домой»
                    // (возврат к `thinkReturn2Base`), клетка предмета сбрасывается.
                    if let Some(Node::Fixed(node)) = self.nodes.get_mut(&body) {
                        node.set_kit_target(None);
                        node.set_state(State::Return2Base);
                    }
                    None
                }
                // Switched off (`sub_5A4B90`). A stopped node is caught in `tick` before it is ever
                // asked to act; this arm exists so a caller restoring a saved node cannot fall
                // through into somebody else's behaviour.
                State::Stopped => None,
                // Handled above, before the class dispatch.
                State::LookRound => None,
            },
            // M11: `AssaultEnemyNode`. The states that HAVE a body in this port are the four whose
            // engine handlers were read whole.
            NodeState::Assault(state) => match state {
                AssaultState::Attack => self.attack_chain(world, body, sensed, from_base),
                // "|A|thinkPursuit: идем в заданную точку" -- the walk `FixedEnemyNode` never
                // makes, because it has no such state.
                AssaultState::Pursuit => {
                    let walked = self.pursuit_step(body, world);
                    self.spent.insert(body);
                    return walked.map(|cell| Act::Pursue { body, cell });
                }
                // `thinkFixed` decided on its own (idle, sweep entry, weapon hunt) and reported the
                // turn through the phase, exactly like `thinkBase`.
                AssaultState::Fixed => return None,
                // KDR-131 волна A: тела `sub_5A7480`/`sub_5A7860` прочитаны (аудит round2 §2):
                // ходьба к chase-паре и подбор `sub_5B8460` на ней; единственный выход обоих —
                // `state = 0` (thinkFixed), взял или нет.
                AssaultState::WeaponSearch | AssaultState::WeaponTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Assault(node)) => node.remembered_enemy(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) if world.body_hex(body) == Some(cell) => {
                            let taken = world.take_weapon_at(body, cell);
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_remembered_enemy(None);
                                node.set_state(AssaultState::Fixed);
                            }
                            return Some(Act::TakeWeapon { body, taken });
                        }
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            // Маршрут пуст — «target_cell = своя клетка, return 1» тела
                            // `sub_5A7480`: следующий проход читает «стоим на ней» и
                            // завершает через подбор. Здесь — сброс клетки, состояние
                            // снимет тик тем же способом.
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_remembered_enemy(None);
                            }
                            None
                        }
                        None => None,
                    }
                }
                // KDR-131 волна C: `sub_5A6F40` — общий ходячий помощник `sub_5B8230(this+72)`
                // над chase-парой: ходьба к запомненной клетке, на прибытии — подбор
                // (`sub_5B64B0`, хвост помощника) и `state = 0`; пустой маршрут — тот же
                // «0» без подбора. Раньше состояние возвращало `None` и тело рапортовало
                // `GaveUp`, ни разу не шагнув к погоне.
                AssaultState::WaitMove => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Assault(node)) => node.remembered_enemy(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) if world.body_hex(body) == Some(cell) => {
                            let taken = world.take_kit(body, cell);
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_state(AssaultState::Fixed);
                            }
                            return Some(Act::TakeKit { body, taken });
                        }
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            // Пустой маршрут — помощник ответил «0»: в thinkFixed.
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_state(AssaultState::Fixed);
                            }
                            None
                        }
                        None => {
                            if let Some(Node::Assault(node)) = self.nodes.get_mut(&body) {
                                node.set_state(AssaultState::Fixed);
                            }
                            None
                        }
                    }
                }
                // `sub_561140` does nothing at all -- and a node in state `6` never reaches `act`
                // anyway, because `tick` asks slot 7 first. `sub_5A7430` puts the node back in
                // `thinkFixed` inside the tick itself and has no act of its own.
                AssaultState::Stopped | AssaultState::Interrupted => None,
                // Handled above, before the class dispatch.
                AssaultState::LookRound => None,
            },
            // KDR-131 волна C: `PatrolEnemyNode`'s own acts. Ноги ходьбы у него те же, что у
            // фиксированного листа (patrol_step / patrol_walk), но состояния — свои семь.
            NodeState::Patrol(state) => match state {
                PatrolState::Attack => self.attack_chain(world, body, sensed, from_base),
                // `thinkPatrol`'s ходячая нога — тот же `patrol_step`, что у листа: кадр либо
                // ведёт тело к точке, либо честно доигрывает ход («мне некуда ходить!!!»).
                PatrolState::Patrol => {
                    let walked = self.patrol_step(body, world);
                    self.spent.insert(body);
                    return walked.then_some(Act::Patrol { body });
                }
                // `sub_5A2B60`/`sub_5A30A0`: ходьба к клетке предмета (+80/+84) и хвост
                // `sub_5B8460` на ней; «домой» у патруля — это thinkPatrol, а не Return2Base.
                PatrolState::WeaponSearch | PatrolState::WeaponTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Patrol(node)) => node.patrol_target(),
                        _ => None,
                    };
                    let Some(cell) = cell else {
                        // Оружия нигде нет: доигрываем ход — прежняя честная дыра.
                        self.spent.insert(body);
                        return Some(Act::GaveUp { body });
                    };
                    if world.body_hex(body) == Some(cell) {
                        let taken = world.take_weapon_at(body, cell);
                        if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                            node.set_patrol_target(None);
                            node.set_state(PatrolState::Patrol);
                        }
                        return Some(Act::TakeWeapon { body, taken });
                    }
                    if world.patrol_walk(body, cell) {
                        return Some(Act::Patrol { body });
                    }
                    // Маршрута нет — к патрулю; следующий thinkPatrol переспросит гейт оружия.
                    if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                        node.set_patrol_target(None);
                        node.set_state(PatrolState::Patrol);
                    }
                    None
                }
                // `sub_5A2330` на точке сбора: тройня подбора + нормализация, затем thinkPatrol.
                PatrolState::ThingTake => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Patrol(node)) => node.patrol_target(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) if world.body_hex(body) == Some(cell) => {
                            let taken = world.take_things_at(body, cell);
                            if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                                node.set_patrol_target(None);
                                node.set_state(PatrolState::Patrol);
                            }
                            return Some(Act::TakeThings { body, taken });
                        }
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                                node.set_patrol_target(None);
                                node.set_state(PatrolState::Patrol);
                            }
                            None
                        }
                        None => None,
                    }
                }
                // `sub_5A0BB0`: в досягаемости — `sub_5B4490(healer, patient)`; иначе — подход
                // к пациенту. Отказ мира снимает пациента и возвращает тело к патрулю.
                PatrolState::Cure => {
                    let patient = self.nodes.get(&body).and_then(|node| match node {
                        Node::Patrol(node) => node.patient(),
                        _ => None,
                    })?;
                    let in_reach = world
                        .bodies_distance(body, patient)
                        .is_none_or(|d| d <= CURE_REACH);
                    if in_reach {
                        if world.cure_ally(body, patient) {
                            if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                                node.set_patient(None);
                                node.set_state(PatrolState::Patrol);
                            }
                            return Some(Act::Cure { body, patient });
                        }
                        return None;
                    }
                    let Some(hex) = world.body_hex(patient) else {
                        if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                            node.set_patient(None);
                            node.set_state(PatrolState::Patrol);
                        }
                        return None;
                    };
                    if world.patrol_walk(body, hex) {
                        return Some(Act::Patrol { body });
                    }
                    // Подхода нет (`55CC20` ложь у движка): пациента снять, к патрулю.
                    if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                        node.set_patient(None);
                        node.set_state(PatrolState::Patrol);
                    }
                    None
                }
                // `sub_5A1E80`'s нога: та же ходьба, но клетка — общая точка `+80/+84`.
                PatrolState::Pursuit => {
                    let cell = match self.nodes.get(&body) {
                        Some(Node::Patrol(node)) => node.patrol_target(),
                        _ => None,
                    };
                    match cell {
                        Some(cell) => {
                            if world.patrol_walk(body, cell) {
                                return Some(Act::Patrol { body });
                            }
                            // Пустой маршрут: точка = своя клетка, следующий проход сдается.
                            if let Some(Node::Patrol(node)) = self.nodes.get_mut(&body) {
                                node.set_patrol_target(None);
                            }
                            None
                        }
                        None => None,
                    }
                }
                PatrolState::Stopped => None,
            },
            // M12 (P1-12): handled above, before the mood and the sweep -- a civilian's whole turn
            // is `CivilianNode::tick` and it never reaches the class dispatch.
            //
            // M12 (P1-14): and the same for the three new classes, whose whole turns are
            // `bot_step`, `bus_step` and `alarmist_step`. Reachable only when `sense` has changed
            // its mind about a body between the frame that built the node and this one.
            NodeState::Civilian(_)
            | NodeState::Bot(_)
            | NodeState::Bus(_)
            | NodeState::Alarmist => None,
        };
        match acted {
            Some(act) => Some(act),
            // It had a target and could act on neither -- see the module doc.
            None => {
                self.spent.insert(body);
                Some(Act::GaveUp { body })
            }
        }
    }
}

/// M12 (P1-12): one body's view of the world, as [`CivilianNode`] wants it.
///
/// The civilian machine asks its questions in the middle of its handlers rather than off a
/// snapshot ([`CivilianWorld`]'s own doc), so it needs the world itself; this binds the body index
/// the [`AiWorld`] methods all take.
struct CivilianBody<'a> {
    world: &'a mut dyn AiWorld,
    body: usize,
}

impl CivilianWorld for CivilianBody<'_> {
    fn roll_int(&mut self, n: u32) -> u32 {
        self.world.roll_int(n)
    }
    fn roll_real(&mut self) -> f32 {
        self.world.roll_real()
    }
    fn here(&self) -> Option<usize> {
        self.world.body_hex(self.body)
    }
    fn point(&mut self) -> Option<CheckPoint> {
        self.world.civilian_point(self.body)
    }
    fn next_point(&mut self) {
        self.world.civilian_next_point(self.body);
    }
    fn walk_to(&mut self, cell: usize) -> bool {
        // The same `sub_55C2E0` + `MoveActivity` a patrol leg queues -- the engine builds both
        // with `sub_5AD870(..., 0x27)`, so there is one route-and-walk here and not two.
        self.world.patrol_walk(self.body, cell)
    }
    fn turn_to(&mut self, facing: f32) -> bool {
        self.world.civilian_turn(self.body, facing)
    }
    fn range(&self) -> i32 {
        self.world.civilian_range(self.body)
    }
    fn wander_budget(&self) -> i32 {
        self.world.civilian_wander_budget(self.body)
    }
    fn weapon_nearby(&self) -> bool {
        self.world.civilian_weapon_nearby(self.body)
    }
    fn loaded_weapon(&self) -> bool {
        self.world.civilian_loaded_weapon(self.body)
    }
    fn has_weapon(&self) -> bool {
        self.world.civilian_has_weapon(self.body)
    }
    fn reload(&mut self) -> bool {
        self.world.civilian_reload(self.body)
    }
    fn set_gait(&mut self, gait: Gait) {
        self.world.civilian_set_gait(self.body, gait);
    }
    fn hostile_in_sight(&self, factions: u32) -> Option<usize> {
        self.world.civilian_hostile(self.body, factions)
    }
    fn shoot(&mut self, target: usize) -> bool {
        self.world.fire(self.body, target)
    }
    fn away_from(&self, target: usize) -> Option<[f32; 3]> {
        self.world.civilian_away_from(self.body, target)
    }
    fn flee_cell(&self, away: [f32; 3], range: i32) -> Option<usize> {
        self.world.civilian_flee_cell(self.body, away, range)
    }
    fn cell_offset(&self, dx: i32, dy: i32) -> Option<usize> {
        self.world.civilian_cell_offset(self.body, dx, dy)
    }
    fn interest_cell(&mut self) -> Option<usize> {
        self.world.civilian_interest_cell(self.body)
    }
    fn take_ground_weapon(&mut self) -> bool {
        self.world.civilian_take_ground_weapon(self.body)
    }
}

/// M12 (P1-14): one body's view of the world, as [`BotNode`] wants it.
///
/// The zone is NOT a field: it is a property of the NODE (`+40..+48` in the engine, rebuilt from
/// the home cell here), so the node hands it to each seam that needs it and the two cannot drift
/// apart.
struct BotBody<'a> {
    world: &'a mut dyn AiWorld,
    body: usize,
}

impl BotWorld for BotBody<'_> {
    fn roll_int(&mut self, n: u32) -> u32 {
        self.world.roll_int(n)
    }
    fn here(&self) -> Option<usize> {
        self.world.body_hex(self.body)
    }
    fn visible_targets(&mut self, zone: Option<BotZone>) -> Vec<usize> {
        self.world.bot_visible_targets(self.body, zone)
    }
    fn reachable_cells(&mut self, zone: Option<BotZone>) -> Vec<usize> {
        self.world.bot_reachable_cells(self.body, zone)
    }
    fn walk_to(&mut self, cell: usize) -> bool {
        // `sub_55C2E0` + `sub_5AD870(..., 0x47)`. The route half is the same one every other class
        // builds, so it goes through the same seam; only the activity type differs, and this port's
        // mover reads no type at all -- see `super::ai_bot::ACTIVITY_BOT`.
        self.world.patrol_walk(self.body, cell)
    }
    fn can_see(&self, target: usize) -> bool {
        self.world.bot_can_see(self.body, target)
    }
    fn target_in_zone(&self, target: usize, zone: BotZone) -> bool {
        self.world.bot_target_in_zone(self.body, target, zone)
    }
    fn approach_cell(&mut self, target: usize) -> Option<usize> {
        self.world.bot_approach_cell(self.body, target)
    }
    fn shoot_above_self(&mut self) -> bool {
        self.world.bot_repair_shot(self.body)
    }
}

/// M12 (P1-14): one bus's view of the world, as [`BusNode`] wants it.
struct BusBody<'a> {
    world: &'a mut dyn AiWorld,
    body: usize,
}

impl BusWorld for BusBody<'_> {
    fn roll_int(&mut self, n: u32) -> u32 {
        self.world.roll_int(n)
    }
    fn here(&self) -> Option<usize> {
        self.world.body_hex(self.body)
    }
    fn cell_kind(&self, cell: usize) -> RouteCell {
        self.world.bus_cell_kind(self.body, cell)
    }
    fn entry_cell(&mut self) -> Option<usize> {
        self.world.bus_entry_cell(self.body)
    }
    fn next_leg(&mut self, from: usize) -> Option<Vec<usize>> {
        self.world.bus_next_leg(self.body, from)
    }
    fn lane_clear(&mut self) -> bool {
        self.world.bus_lane_clear(self.body)
    }
    fn mark(&mut self) {
        self.world.bus_mark(self.body);
    }
    fn take_off_map(&mut self) {
        self.world.bus_take_off_map(self.body);
    }
    fn drop_passengers(&mut self) -> bool {
        self.world.bus_drop_passengers(self.body)
    }
    fn put_on_map(&mut self, cell: usize) -> bool {
        self.world.bus_put_on_map(self.body, cell)
    }
    fn drive(&mut self, path: &[usize]) -> bool {
        self.world.bus_drive(self.body, path)
    }
}

/// M12 (P1-14): one alarmist's view of the world -- one seam, and it is a write.
struct AlarmistBody<'a> {
    world: &'a mut dyn AiWorld,
    body: usize,
}

impl AlarmistWorld for AlarmistBody<'_> {
    fn force_shock(&mut self) {
        self.world.force_shock(self.body);
    }
}

/// The half of [`Inputs`] this port can answer, and honest defaults for the half it cannot.
fn inputs_from(in_combat: bool, sensed: &Sensed) -> Inputs {
    Inputs {
        in_combat,
        previous_action_busy: sensed.previous_action_busy,
        can_act: sensed.can_act,
        // KDR-147/D6: `sub_5B60F0` — «человек и сидит», не «есть MP»; см. [`Sensed::is_sitting`].
        is_sitting: sensed.is_sitting,
        has_usable_weapon: sensed.has_usable_weapon,
        target_found: sensed.target.is_some(),
        // KDR-131: this field feeds ONLY the assault class's `WaitMove` arm (`AiSide::tick`
        // overwrites it from the node's chase cell). The fixed class's state `7` is `KitTake`,
        // driven by `kit_site` -- the old reading ("PursueLastSeen", remembered enemy position)
        // was a guess the disassembler has retired.
        remembered_enemy_position: false,
        aimed_at_target: sensed.aimed_at_target,
        // M8.1: the interrupt field (`+0x24`) carries the original's codes now. F2.1 (G5):
        // код `7` («закончились мувпоинты») сюда НЕ выводится из `can_act == false` — он
        // приходит СОБЫТИЕМ канала ([`AiWorld::take_move_points_interrupt`], писатель — мир
        // при завершении движения с mp == 0) и доставляется в arms'ах [`AiSide::tick`].
        // РАЗЛИЧИЕ «хвост vs код 7»: хвост диспетчера `sub_5B8160` (`phase == 3` ИЛИ mp == 0
        // → ход сдан) — честный конец хода на пустом бюджете БЕЗ всякого события; код 7 —
        // событие ДОИГРАВШЕГО ДВИЖЕНИЯ, и свитч `thinkAttack` разбирает его ДО хвоста.
        // Тело с пустым бюджетом и не начатым движением код 7 не получает вовсе.
        // Code `5` ("увидел нового врага", KDR-113) reaches the Fixed node through
        // `AiSide::new_enemy_interrupts` in the Fixed arm of `tick` -- not through `Sensed`.
        //
        // M11: code `1` DOES have a writer for an assault body. "Нет линии огня" is exactly what
        // `Sensed::aimed_at_target == false` means with a target in sight, and `thinkAttack`'s
        // code-`1` branch is the one that prints "подойдем поближе" and walks. Only the assault
        // class is fed it: `FixedEnemyNode`'s own code-`1` branch has no routing call at all, so
        // handing the fixed leaf this code would invent an approach the engine does not make.
        //
        // KDR-131: BOTH classes are fed code `1` now, and for a turned body only -- the engine's
        // writer is the SHOOT activity's own failure (`thinkAttack` subscribes the node to event
        // `1` right after `sub_5B71A0` succeeds), which is "aimed and still cannot fire", not
        // "still swinging around". The fixed leaf's handler does not route on it (its answer is
        // retarget-or-give-up), so nothing invents a walk. `4`/`5` stay writerless: the reaction
        // subsystem of the engine is its activity layer, which this port resolves inside one
        // frame -- see `Sensed::shot_fired_nearby` for the one reaction that DOES reach a node.
        interrupt: if sensed.target.is_some()
            && sensed.turned_onto_target
            && !sensed.aimed_at_target
        {
            Interrupt::NoLineOfFire
        } else {
            Interrupt::None
        },
        // KDR-131: see `Sensed::next_target` -- filled by `AiSide::tick` from the node's own
        // ignore list; left `None` here so a caller that never runs the re-focus stays honest.
        next_target: sensed.next_target,
        // KDR-131: the assault class does NOT read this (its event-`6` handler raises the shot-at
        // flag instead), so it is gated to the fixed leaf.
        shot_fired_nearby: sensed.shot_fired_nearby && !sensed.assault,
        // KDR-131: see `Sensed::kit_site`. `AiSide::tick` overwrites this from the node's stored
        // point once the node is IN `KitTake` -- the engine keeps the cell on the node (`+64/+68`),
        // not in the world.
        kit_site: sensed.kit_site,
        at_home: sensed.at_home,
        route_available: sensed.route_to_target,
        // There are no dropped weapons to look for: `death::corpse_fate` drops loot, but no body
        // ever picks any up.
        weapon_site_known: false,
        weapon_taken: false,
        // The sub-machine of state `7` used to be reported finished unconditionally, which made
        // the state fall straight through. KDR-131 gave the state a body: the walk-and-take is
        // driven by `AiSide::act` (`State::KitTake`), which is also what moves the node on to
        // `Return2Base`, so the honest default here is "not finished".
        sub_machine_finished: false,
        // M9: which leaf class this body would be -- a patrolling one has no look-round state.
        patrols: sensed.patrols,
        // M9: ...and a tech one has no weapon-search state.
        tech: sensed.tech,
        // M11: the assault class's own inputs. `at_remembered_position` and
        // `remembered_enemy_position` are overwritten by `AiSide::tick` from the NODE, which is
        // where the chased cell lives; they are left false here rather than guessed.
        shot_at: sensed.shot_at,
        enemy_reported: sensed.enemy_reported,
        at_remembered_position: false,
        target_hex: sensed.target_hex,
        // `sub_5A5730` never queues a repositioning walk in this port -- the hex comparators are
        // not ported. See `Inputs::repositioning`.
        repositioning: false,
        // KDR-131 волна C: входы патрульного класса. `patient_in_reach` заполняет тик
        // из узла (чей пациент) и мира (сколько до него) — здесь честный `false`.
        has_grenade: sensed.has_grenade,
        has_medikit: sensed.has_medikit,
        wounded_ally: sensed.wounded_ally,
        item_site: sensed.item_site,
        patient_in_reach: false,
        at_spawn_heading: sensed.at_spawn_heading,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world of plain numbers: what each body senses, and a log of what was done to it.
    #[derive(Debug, Default)]
    struct FakeWorld {
        in_combat: bool,
        bodies: Vec<usize>,
        sensed: BTreeMap<usize, Sensed>,
        /// Bodies whose `fire` is refused by the world.
        refuse_fire: BTreeSet<usize>,
        /// Bodies whose `approach` is refused by the world.
        refuse_approach: BTreeSet<usize>,
        /// Bodies whose `flee` is refused by the world.
        refuse_flee: BTreeSet<usize>,
        /// Bodies whose `wander` is refused by the world.
        refuse_wander: BTreeSet<usize>,
        /// M12: bodies for which the comparator picked a cell OTHER than the one they stand on, so
        /// `reposition` reports a walk. Empty by default -- every test written before M12 therefore
        /// asks exactly what it used to.
        offer_reposition: BTreeSet<usize>,
        fired: Vec<(usize, usize)>,
        approached: Vec<(usize, usize)>,
        /// M12: every `reposition` call, refused or not -- so a test can tell "was not asked" from
        /// "was asked and stayed put".
        reposition_calls: Vec<(usize, usize)>,
        /// KDR-113: sightings the world still owes the side -- what
        /// [`AiWorld::take_walk_interrupt`] drains.
        walk_interrupts: BTreeMap<usize, usize>,
        /// F2.1 (G5): события «кончились мувпоинты» (код `7`), которые мир ещё должен
        /// доставить — что [`AiWorld::take_move_points_interrupt`] гасит. Пишут ходьбой с
        /// `walk_ends_turn` (мини-модель «движение доиграло на mp == 0») и тесты напрямую.
        move_points_spent: BTreeSet<usize>,
        /// M12 (P1-11): which comparator each `reposition` call asked for. Separate from
        /// `reposition_calls` so the tests written before the comparators landed keep reading the
        /// pair they were written against.
        reposition_kinds: Vec<HexComparatorKind>,
        fled: Vec<(usize, usize)>,
        wandered: Vec<usize>,
        turned: Vec<(usize, usize)>,
        swept: Vec<(usize, u32)>,
        refuse_sweep: BTreeSet<usize>,
        /// M9 patrol: where each body stands, so "arrived at the stored point" can be staged.
        stands_on: BTreeMap<usize, usize>,
        /// The hex [`AiWorld::patrol_draw`] hands out next.
        next_draw: usize,
        /// Points [`AiWorld::patrol_walk`] refuses to route to -- the empty-route case.
        unreachable: BTreeSet<usize>,
        /// Which bodies drew a point, and which points were actually walked to.
        draws: Vec<usize>,
        walked_to: Vec<(usize, usize)>,
        /// M12 (P1-12): which bodies asked their `CheckPoints` object for its current point.
        civilian_draws: Vec<usize>,
        /// ...and which asked it to move on to the next one (state `3`'s re-draw loop).
        civilian_redraws: Vec<usize>,
        /// ...and which turned onto a route point's heading, with the heading (state `5`).
        civilian_turns: Vec<(usize, f32)>,
        /// The scalar behind both `civilian_range` and `civilian_wander_budget`. Above
        /// `CIVILIAN_IDLE_MIN_BUDGET` so a civilian of this world has something to do.
        civilian_budget: i32,
        /// `sub_510BE0`'s answer. `1.0` refuses the 40% interest branch, which is what makes the
        /// default path fall through to the route point.
        next_real: f32,
        /// Whether the route point asks for a pause on arrival -- `CircleCheckPoints` never does.
        point_waits: bool,
        /// Bodies for which `sub_597BA0` says there is a weapon within reach.
        weapon_nearby: BTreeSet<usize>,
        /// The cell `civilian_flee_cell` hands out; `None` makes the projection fail.
        flee_cell: Option<usize>,
        /// The cell `sub_5B59A0` hands out.
        interest_cell: Option<usize>,
        /// Hits waiting to be delivered to a civilian node.
        civilian_hits: BTreeMap<usize, CivilianAttacker>,
        /// M11: the cell each trigger hands back when the node consumes it.
        pursuit_cells: BTreeMap<(usize, PursuitTrigger), usize>,
        /// M11: which triggers were consumed, in order -- the flag must be taken exactly once.
        triggers_taken: Vec<(usize, PursuitTrigger)>,
        /// M11: `sub_596A40`'s broadcasts.
        alerted: Vec<(usize, usize)>,
        /// KDR-131 волна C: радиус каждого broadcast — 22.0 у штурмовика/патруля, 34.0 у гвардии.
        alert_ranges: Vec<f32>,
        /// KDR-131 волна C: вызовы хвоста точки сбора и его ответ.
        things_taken: Vec<(usize, usize)>,
        take_things_ok: bool,
        /// KDR-131 волна C: вызовы лечения союзника и его ответ.
        cures: Vec<(usize, usize)>,
        cure_ok: bool,
        /// KDR-131 волна C: ответ `bodies_distance` — `None` значит «мир молчит», что
        /// читается «в досягаемости» (машина завершается, а не ходит вечно).
        distance_answer: Option<f32>,
        /// KDR-131 волна C: выключать ли телу `can_act` после выстрела — мини-модель
        /// биллинга MP (у фейка очки не убывают, и ход из вооружённых тел не кончился бы).
        fire_ends_turn: bool,
        /// KDR-131 волна D: ходьба списывает ход — мини-модель биллинга MP для пробы
        /// «мирная сторона доигрывает без предохранителя» (мгновенные маршруты фейка
        /// иначе крутят бота/мирного на месте вечно).
        walk_ends_turn: bool,
        /// KDR-131 волна D: `sub_5AD010` -- «реакция паники ещё играет».
        panic_playing: bool,
        /// KDR-131 волна D: ответ `sub_5AD200` на выдаче (`None` = normal).
        panic_state: Option<crate::logic::panic::PanicState>,
        /// KDR-131 волна C: курсы расстановки и журнал доворотов на курс.
        spawn_facings: BTreeMap<usize, f32>,
        heading_turns: Vec<(usize, f32)>,
        /// M11: bodies whose shot-at flag was dropped by the state gate.
        forgotten: Vec<usize>,
        /// M12 (P1-14): what `sub_5B4CB0` hands a bot.
        bot_visible: Vec<usize>,
        /// ...and what `sub_55C270(..., 4)` does.
        bot_reachable: Vec<usize>,
        /// Every zone argument the bot seams were called with -- the check that a `t_bot` never
        /// asks an unzoned question and an `a_bot` never asks a zoned one.
        bot_zones_asked: Vec<Option<BotZone>>,
        /// Bodies that asked for the repair bot's shot into the air.
        repair_shots: Vec<usize>,
        /// Whether that shot is taken. `false` by default, which is what `GameScene` answers.
        repair_shot_ok: bool,
        /// M12 (P1-14): bodies an `AlarmistNode` forced into `shock`.
        forced_shocks: Vec<usize>,
        /// M12 wave 2: every `sub_545F70` a civilian node made, in order.
        gaits: Vec<(usize, Gait)>,
        /// KDR-131: what `visible_targets` hands a combat node. Empty by default, which
        /// `AiSide::tick` reads as "the one target `sense` named is all there is".
        visible: Vec<usize>,
        /// KDR-131: targets `aimed_at` answers `true` for. Empty by default -- the conservative
        /// end, where a re-focused node will not fire.
        aimed_bodies: BTreeSet<usize>,
        /// KDR-131: whether `take_kit` succeeds. `true` by default.
        take_kit_ok: bool,
        /// KDR-131: every `take_kit` call.
        kits_taken: Vec<(usize, usize)>,
        /// KDR-147/D6: every `stand_up` call.
        stood_up: Vec<usize>,
        /// Whether `stand_up` succeeds. `false` by default, like `take_kit_ok` -- a test that
        /// wants the stand-up to succeed sets it, and the fake world then also flips the body's
        /// own `is_sitting` off, so a stood-up body reads as standing on the next frame exactly
        /// like `GameScene`'s does.
        stand_up_ok: bool,
        /// KDR-131 волна A: the cell `weapon_site` hands each body (`sub_5B59A0`).
        weapon_sites: BTreeMap<usize, usize>,
        /// KDR-131 волна A: every `weapon_site` question, in order.
        weapon_site_asked: Vec<usize>,
        /// KDR-131 волна B2: every `take_weapon_at` arrival, refused or not.
        weapons_taken: Vec<(usize, usize)>,
        /// KDR-131 волна A1: each body's home (`thinkReturn2Base`'s walk target).
        spawn_hexes: BTreeMap<usize, usize>,
        /// KDR-131 волна A4: the winner `firing_cell` hands each body; absent = `None`
        /// («резерв исчерпан / диск пуст»).
        firing_cells: BTreeMap<usize, usize>,
        /// KDR-131 волна A4: every `firing_cell` question.
        firing_cells_asked: Vec<usize>,
        /// KDR-131 волна B1: every `self_heal` question.
        healed: Vec<usize>,
        /// Whether `self_heal` succeeds.
        self_heal_ok: bool,
        /// KDR-131 волна D: every `arm_grenade` question, in order.
        grenade_asked: Vec<usize>,
        /// KDR-131 волна D: bodies whose `arm_grenade` answers `true` — «граната в руках,
        /// гейт `5B7900`+`5B4310` прошёл, бросай».
        grenade_armed: BTreeSet<usize>,
        /// KDR-131 хвост: сущности, умершие с точки зрения события 3 (`body_gone`).
        gone_bodies: BTreeSet<usize>,
        /// KDR-131 хвост: тела, у которых `forget_dead_report` был спрошен.
        dead_reports: Vec<usize>,
        /// KDR-131 хвост (B6): every `sit_down` call.
        sat_down: Vec<usize>,
        /// KDR-131 хвост (B6): every `stance_by_health` call.
        health_stanced: Vec<usize>,
        /// F1.1/F1.3 (G3): whose body's activity is playing right now — шов
        /// [`AiWorld::activity_owner`]. `None` по умолчанию: фейк без активностей не
        /// держит ход никогда. Тесты ставят `Some(body)`, чтобы сдержать курсор на
        /// ходящем ребёнке или проверить пер-тельность busy.
        activity_owner: Option<usize>,
        /// F1.2: every `sense` question, in order — проба «курсор не откатывается за
        /// сыгравших детей»: тело позади курсора не спрашивается вовсе. `RefCell`, потому
        /// что шов `sense(&self)`.
        sense_asked: std::cell::RefCell<Vec<usize>>,
    }

    /// The hex a fake body stands on unless a test says otherwise.
    const HOME_HEX: usize = 100;

    /// M11: where the fake target stands, so an assault node has a cell to chase once the target
    /// is taken away from it.
    const TARGET_HEX: usize = 200;

    impl FakeWorld {
        fn armed_and_aimed(bodies: &[usize], target: usize) -> Self {
            let mut world = FakeWorld {
                in_combat: true,
                bodies: bodies.to_vec(),
                // M12 (P1-12): a civilian of this world has enough budget to bother
                // (`CIVILIAN_IDLE_MIN_BUDGET` is `3`) and loses the 40% interest roll, so its
                // default path is the route point. Both are overridden per test.
                civilian_budget: 10,
                next_real: 1.0,
                ..Default::default()
            };
            for &body in bodies {
                world.sensed.insert(
                    body,
                    Sensed {
                        previous_action_busy: false,
                        can_act: true,
                        // The fake bodies stand by default (`Sensed::is_sitting` is `false`);
                        // tests that need a sitting body set the field themselves.
                        is_sitting: false,
                        has_usable_weapon: true,
                        target: Some(target),
                        aimed_at_target: true,
                        // The fake bodies start already turned onto their target: these tests are
                        // about the turn machinery, not about the M8.3 angle gate, which has its
                        // own tests below.
                        turned_onto_target: true,
                        route_to_target: true,
                        at_home: true,
                        mood: Mood::Normal,
                        patrols: false,
                        civilian: None,
                        tech: false,
                        // M11: the fixed class by default, so every test written before the
                        // assault node existed keeps asking exactly what it used to.
                        assault: false,
                        assault_tech: false,
                        shot_at: false,
                        enemy_reported: false,
                        target_hex: Some(TARGET_HEX),
                        // A body that is `armed_and_aimed` is by construction one that can engage
                        // from where it stands -- `sub_5B6130`'s own answer, so `thinkBase` hands
                        // it straight to `thinkAttack` without choosing a cell.
                        target_in_weapon_range: true,
                        // The tests below write their own targets: the group question (KDR-7) is
                        // the scene's, not the fake world's.
                        group_spotted_enemy: false,
                        // KDR-131: the re-focus seams. Tests that need a second visible target or
                        // a shot reaction write their own.
                        next_target: None,
                        shot_fired_nearby: false,
                        kit_site: None,
                        // KDR-131 волна A: no ground weapon anywhere, unless a test drops one.
                        weapon_site: None,
                        // KDR-131 волна C: патрульные входы — по умолчанию «мир молчит»
                        // (ни гранат, ни аптечек, ни раненых, ни предметов на земле).
                        has_grenade: false,
                        has_medikit: false,
                        wounded_ally: None,
                        item_site: None,
                        at_spawn_heading: true,
                    },
                );
            }
            world
        }
    }

    impl AiWorld for FakeWorld {
        fn in_combat(&self) -> bool {
            self.in_combat
        }
        fn side_bodies(&self, _side_code: i32) -> Vec<usize> {
            self.bodies.clone()
        }
        fn sense(&self, body: usize) -> Sensed {
            self.sense_asked.borrow_mut().push(body);
            self.sensed.get(&body).copied().unwrap_or_default()
        }
        fn activity_owner(&self) -> Option<usize> {
            self.activity_owner
        }
        fn visible_targets(&mut self, _body: usize) -> Vec<usize> {
            self.visible.clone()
        }
        fn aimed_at(&self, _body: usize, target: usize) -> bool {
            self.aimed_bodies.contains(&target)
        }
        fn turned_onto(&self, _body: usize, _target: usize) -> bool {
            true
        }
        fn take_kit(&mut self, body: usize, cell: usize) -> bool {
            self.kits_taken.push((body, cell));
            self.take_kit_ok
        }
        fn spawn_hex(&self, body: usize) -> Option<usize> {
            self.spawn_hexes.get(&body).copied()
        }
        fn weapon_site(&mut self, body: usize) -> Option<usize> {
            self.weapon_site_asked.push(body);
            self.weapon_sites.get(&body).copied()
        }
        fn take_weapon_at(&mut self, body: usize, cell: usize) -> bool {
            self.weapons_taken.push((body, cell));
            true
        }
        fn take_things_at(&mut self, body: usize, cell: usize) -> bool {
            self.things_taken.push((body, cell));
            self.take_things_ok
        }
        fn cure_ally(&mut self, body: usize, patient: usize) -> bool {
            self.cures.push((body, patient));
            self.cure_ok
        }
        fn bodies_distance(&self, _a: usize, _b: usize) -> Option<f32> {
            self.distance_answer
        }
        fn spawn_facing(&self, body: usize) -> Option<f32> {
            self.spawn_facings.get(&body).copied()
        }
        fn turn_to_heading(&mut self, body: usize, heading: f32) -> bool {
            self.heading_turns.push((body, heading));
            // Как `set_stance` у настоящего мира: фейк пишет «живой» курс, чтобы следующий
            // sense увидел разворот.
            if let Some(s) = self.sensed.get_mut(&body) {
                s.at_spawn_heading = true;
            }
            true
        }
        fn firing_cell(&mut self, body: usize, _target: usize) -> Option<usize> {
            self.firing_cells_asked.push(body);
            self.firing_cells.get(&body).copied()
        }
        fn self_heal(&mut self, body: usize) -> bool {
            self.healed.push(body);
            self.self_heal_ok
        }
        fn stand_up(&mut self, body: usize) -> bool {
            self.stood_up.push(body);
            if self.stand_up_ok {
                // The real scene's `set_stance` writes the field, so the next `sense` reads a
                // standing body; the fake world does the same to its own snapshot.
                if let Some(s) = self.sensed.get_mut(&body) {
                    s.is_sitting = false;
                }
                true
            } else {
                false
            }
        }
        fn body_gone(&self, _body: usize, other: usize) -> bool {
            self.gone_bodies.contains(&other)
        }
        fn forget_dead_report(&mut self, body: usize) {
            self.dead_reports.push(body);
        }
        fn sit_down(&mut self, body: usize) -> bool {
            self.sat_down.push(body);
            // Успех по умолчанию: фейк сразу «сидит», но у него `is_sitting` и так false —
            // сессий приседа, влияющих на следующий sense, здесь не моделируется.
            true
        }
        fn stance_by_health(&mut self, body: usize) -> bool {
            self.health_stanced.push(body);
            true
        }
        fn fire(&mut self, body: usize, target: usize) -> bool {
            if self.refuse_fire.contains(&body) {
                return false;
            }
            self.fired.push((body, target));
            if self.fire_ends_turn {
                // Хвост диспетчера кончает ход на `MP == 0`; выстрел в реальной сцене
                // списывает цену. Мини-модель для пробы «полный ход».
                if let Some(s) = self.sensed.get_mut(&body) {
                    s.can_act = false;
                }
            }
            true
        }
        fn arm_grenade(&mut self, body: usize, _target: usize) -> bool {
            self.grenade_asked.push(body);
            self.grenade_armed.contains(&body)
        }
        fn approach(&mut self, body: usize, target: usize) -> bool {
            if self.refuse_approach.contains(&body) {
                return false;
            }
            self.approached.push((body, target));
            true
        }
        fn reposition(&mut self, body: usize, target: usize, kind: HexComparatorKind) -> bool {
            self.reposition_calls.push((body, target));
            self.reposition_kinds.push(kind);
            self.offer_reposition.contains(&body)
        }
        fn flee(&mut self, body: usize, from: usize) -> bool {
            if self.refuse_flee.contains(&body) {
                return false;
            }
            self.fled.push((body, from));
            true
        }
        fn turn_toward(&mut self, body: usize, target: usize) -> bool {
            self.turned.push((body, target));
            true
        }
        fn sweep_turn(&mut self, body: usize, leg: u32) -> bool {
            if self.refuse_sweep.contains(&body) {
                return false;
            }
            self.swept.push((body, leg));
            true
        }
        fn body_hex(&self, body: usize) -> Option<usize> {
            Some(self.stands_on.get(&body).copied().unwrap_or(HOME_HEX))
        }

        // -- M12 (P1-12): the civilian seams. A body of this fake world has a budget big enough to
        // walk, one route point to walk to, and neither a weapon nor anything to be angry at, so
        // the machine's default path is 0 -> 8 -> 3 -> walk.

        fn roll_int(&mut self, n: u32) -> u32 {
            // Deterministic, and deliberately the SMALLEST legal answer: state `3` then makes
            // exactly one attempt and re-draws zero times, which is what makes `civilian_draws`
            // readable in a test.
            let _ = n;
            0
        }
        fn roll_real(&mut self) -> f32 {
            self.next_real
        }
        fn civilian_point(&mut self, body: usize) -> Option<CheckPoint> {
            self.civilian_draws.push(body);
            if self.refuse_wander.contains(&body) {
                return None;
            }
            Some(CheckPoint {
                cell: self.next_draw,
                facing_radians: 1.0,
                wait: self.point_waits,
            })
        }
        fn civilian_next_point(&mut self, body: usize) {
            self.civilian_redraws.push(body);
        }
        fn civilian_turn(&mut self, body: usize, facing: f32) -> bool {
            self.civilian_turns.push((body, facing));
            true
        }
        fn civilian_range(&self, _body: usize) -> i32 {
            self.civilian_budget
        }
        fn civilian_wander_budget(&self, _body: usize) -> i32 {
            self.civilian_budget
        }
        fn civilian_weapon_nearby(&self, body: usize) -> bool {
            self.weapon_nearby.contains(&body)
        }
        fn civilian_loaded_weapon(&self, body: usize) -> bool {
            self.sense(body).has_usable_weapon
        }
        fn civilian_has_weapon(&self, body: usize) -> bool {
            self.sense(body).has_usable_weapon
        }
        fn civilian_set_gait(&mut self, body: usize, gait: Gait) {
            self.gaits.push((body, gait));
        }
        fn civilian_hostile(&self, body: usize, factions: u32) -> Option<usize> {
            (factions != 0).then(|| self.sense(body).target).flatten()
        }
        fn civilian_away_from(&self, _body: usize, _target: usize) -> Option<[f32; 3]> {
            Some([1.0, 0.0, 0.0])
        }
        fn civilian_flee_cell(&self, _body: usize, _away: [f32; 3], _range: i32) -> Option<usize> {
            self.flee_cell
        }
        fn civilian_cell_offset(&self, _body: usize, dx: i32, dy: i32) -> Option<usize> {
            self.flee_cell
                .map(|cell| cell + (dx + dy).unsigned_abs() as usize)
        }
        fn civilian_interest_cell(&mut self, _body: usize) -> Option<usize> {
            self.interest_cell
        }
        fn take_civilian_hit(&mut self, body: usize) -> Option<CivilianAttacker> {
            self.civilian_hits.remove(&body)
        }

        fn patrol_draw(&mut self, body: usize) -> Option<usize> {
            if self.refuse_wander.contains(&body) {
                // "мне некуда ходить!!!" -- the empty candidate set.
                return None;
            }
            self.draws.push(body);
            Some(self.next_draw)
        }

        fn panic_reaction_playing(&self, _body: usize) -> bool {
            self.panic_playing
        }
        fn refresh_panic(&mut self, _body: usize) -> Option<crate::logic::panic::PanicState> {
            self.panic_state
        }
        fn patrol_walk(&mut self, body: usize, target: usize) -> bool {
            if self.unreachable.contains(&target) {
                return false;
            }
            self.wandered.push(body);
            self.walked_to.push((body, target));
            if self.walk_ends_turn {
                // Мини-модель биллинга: маршрут съел остаток очков...
                if let Some(s) = self.sensed.get_mut(&body) {
                    s.can_act = false;
                }
                // ...и мир пишет СОБЫТИЕ 7, как сцена при завершении движения с mp == 0.
                self.move_points_spent.insert(body);
            }
            true
        }

        fn alert_allies(&mut self, body: usize, target: usize, range: f32) {
            self.alerted.push((body, target));
            self.alert_ranges.push(range);
        }

        fn take_pursuit_trigger(&mut self, body: usize, which: PursuitTrigger) -> Option<usize> {
            let cell = self.pursuit_cells.remove(&(body, which))?;
            self.triggers_taken.push((body, which));
            Some(cell)
        }

        fn forget_being_shot_at(&mut self, body: usize) {
            self.forgotten.push(body);
        }

        // -- KDR-113 -------------------------------------------------------------------------

        fn take_walk_interrupt(&mut self, body: usize) -> Option<usize> {
            self.walk_interrupts.remove(&body)
        }

        // -- F2.1 (G5) ----------------------------------------------------------------------

        fn take_move_points_interrupt(&mut self, body: usize) -> bool {
            self.move_points_spent.remove(&body)
        }

        // -- M12 (P1-14) --------------------------------------------------------------------

        fn bot_visible_targets(&mut self, _body: usize, zone: Option<BotZone>) -> Vec<usize> {
            self.bot_zones_asked.push(zone);
            self.bot_visible.clone()
        }
        fn bot_reachable_cells(&mut self, _body: usize, zone: Option<BotZone>) -> Vec<usize> {
            self.bot_zones_asked.push(zone);
            self.bot_reachable.clone()
        }
        fn bot_can_see(&self, _body: usize, _target: usize) -> bool {
            true
        }
        fn bot_target_in_zone(&self, _body: usize, _target: usize, _zone: BotZone) -> bool {
            true
        }
        fn bot_approach_cell(&mut self, _body: usize, _target: usize) -> Option<usize> {
            Some(TARGET_HEX)
        }
        fn bot_repair_shot(&mut self, body: usize) -> bool {
            self.repair_shots.push(body);
            self.repair_shot_ok
        }
        fn bot_home_cell(&self, _body: usize) -> Option<usize> {
            Some(HOME_HEX)
        }
        fn force_shock(&mut self, body: usize) {
            self.forced_shocks.push(body);
        }
    }

    /// Out of combat a side plays out without acting at all -- the combat gate of
    /// `sub_59CCE0`, which is what a computer side did before any tree existed.
    ///
    /// KDR-131 волна F1.2: «один кадр» стало «по кадру на ребёнка»: полный кадр получает
    /// только курсорный ребёнок (`sub_596870`), и каждый из трёх сдаёт ход своим тиком.
    #[test]
    fn out_of_combat_a_side_plays_out_in_one_frame_without_acting() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2, 3], 9);
        world.in_combat = false;
        let mut side = AiSide::new(2);
        for frame in 1..4 {
            let tick = side.tick(&mut world);
            assert_eq!(
                tick.acted, None,
                "frame {frame}: nothing may be fired out of combat"
            );
            assert_eq!(
                tick.fraction,
                frame as f32 / 3.0,
                "frame {frame}: one more child has landed its weight"
            );
        }
        let tick = side.tick(&mut world);
        assert!(tick.done, "три ребёнка — три кадра, ход доигран");
        assert_eq!(tick.fraction, 1.0);
        assert_eq!(side.spent_count(), 3);
        assert!(world.fired.is_empty(), "nothing may be fired out of combat");
    }

    /// A side with no bodies is done immediately, and its fraction is zero rather than a division
    /// by zero.
    #[test]
    fn an_empty_side_is_done_and_reports_zero() {
        let mut world = FakeWorld {
            in_combat: true,
            ..Default::default()
        };
        let mut side = AiSide::new(8);
        let tick = side.tick(&mut world);
        assert!(tick.done);
        assert_eq!(tick.fraction, 0.0);
        assert!(!tick.exhausted);
    }

    /// In combat exactly ONE body acts per frame, and the bodies take their turns in order.
    ///
    /// KDR-131 волна F1.2: «кто действует» решает КУРСОР (`sub_596870`), а не «первое
    /// несыгравшее тело»: кадр отдаётся `order[cursor]`, и следующий ребёнок получает кадр
    /// только после того, как курсорный сообщил «отходил». Поэтому кадр, на котором тело 4
    /// доигрывает (кончились очки), кадра телу 7 уже не приносит — оно играет следующим.
    #[test]
    fn one_body_acts_per_frame_and_they_go_in_order() {
        let mut world = FakeWorld::armed_and_aimed(&[4, 7], 9);
        let mut side = AiSide::new(2);

        let first = side.tick(&mut world);
        assert_eq!(first.acted, Some(Act::Fire { body: 4, target: 9 }));
        assert_eq!(world.fired, vec![(4, 9)]);
        assert!(!first.done, "a body with MP left holds the turn");
        assert_eq!(side.cursor(), 0, "body 4 is still the cursor child");

        // Body 4 runs out of move points: ITS frame plays it out, and the cursor moves on.
        world.sensed.entry(4).and_modify(|s| s.can_act = false);
        let second = side.tick(&mut world);
        assert_eq!(
            world.fired,
            vec![(4, 9)],
            "the played-out frame fires nothing and nobody else's"
        );
        assert!(!second.done);
        assert_eq!(side.cursor(), 1, "the cursor passed body 4");
        assert_eq!(side.completed_weight(), 1.0, "slot4 = 1.0 landed");

        // Body 7's frame.
        let third = side.tick(&mut world);
        assert_eq!(third.acted, Some(Act::Fire { body: 7, target: 9 }));
        assert_eq!(world.fired, vec![(4, 9), (7, 9)]);
        assert!(!third.done);

        // Both out of points: body 7's played-out frame finishes the side.
        world.sensed.entry(7).and_modify(|s| s.can_act = false);
        let fourth = side.tick(&mut world);
        assert!(fourth.done);
        assert_eq!(fourth.acted, None);
        assert_eq!(world.fired.len(), 2, "a played-out side fires nothing");
        assert_eq!(side.cursor(), 2, "cursor == хвост");
        assert_eq!(side.still_holding(), vec![]);
    }

    /// M8.5: a body with nothing to attack sweeps -- three `RotateActivity` legs -- and THEN its
    /// turn is over. Before this it sat in `LookRound` without acting and without playing out,
    /// which is what stalled a live run's enemy side into the frame budget.
    #[test]
    fn a_body_with_no_target_sweeps_three_legs_and_then_plays_out() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.route_to_target = false;
            s.at_home = true;
        });
        let mut side = AiSide::new(2);

        // `thinkBase`'s retry counter runs over TURNS, not frames: each retry declares the turn
        // played out ("еще не время обернуться"), so the body has to be handed whole turns before
        // it gives up and looks around.
        // M9: the original increments BEFORE comparing (`++counter >= 3`), so two turns are idle
        // and the THIRD is the sweep -- `RETRY_LIMIT` turns in total, not `RETRY_LIMIT + 1`.
        for _ in 0..crate::logic::ai_node::RETRY_LIMIT {
            side.tick(&mut world);
            side.begin_turn();
        }
        assert_eq!(side.state_of(1), Some(State::LookRound));

        // Leg `0` is queued on the very frame the node ENTERS the sweep -- that frame is the last
        // one of the loop above, which is why the journal is checked rather than a fresh loop.
        assert_eq!(world.swept, vec![(1, 0)]);

        // Legs `1` and `2` follow, one per frame, and then the node leaves for `Base`.
        let mut done = false;
        for _ in 0..8 {
            let tick = side.tick(&mut world);
            if side.state_of(1) == Some(State::Base) {
                done = tick.done;
                break;
            }
        }
        assert_eq!(
            world.swept,
            vec![(1, 0), (1, 1), (1, 2)],
            "three legs, in the engine's order, once each"
        );
        assert_eq!(side.state_of(1), Some(State::Base));
        assert!(done, "the sweep finished, so the side has played out");
    }

    /// A body that cannot turn at all does not hold the turn open -- the arm that stalled the live
    /// run is closed on both sides.
    #[test]
    fn a_body_that_cannot_sweep_ends_its_turn_instead_of_holding_it() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.route_to_target = false;
            s.at_home = true;
        });
        world.refuse_sweep.insert(1);
        let mut side = AiSide::new(2);

        // Three turns raise the counter to `RETRY_LIMIT`; the FOURTH is the one that reads it and
        // leaves for the sweep.
        for _ in 0..=crate::logic::ai_node::RETRY_LIMIT {
            side.tick(&mut world);
            side.begin_turn();
        }
        assert_eq!(side.state_of(1), Some(State::LookRound));

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(tick.done, "a body that cannot sweep must not hold the turn");
        assert!(world.swept.is_empty());
    }

    /// M8.3: the angle gate. A body with a clear line of fire that is LOOKING THE WRONG WAY turns
    /// first -- `thinkAttack` queues a `RotateActivity` instead of the shot.
    #[test]
    fn a_body_not_turned_onto_its_target_turns_before_it_fires() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.turned_onto_target = false);
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Turn { body: 1, target: 9 }));
        // The shot did NOT happen this frame, even though the line of fire was clear.
        assert!(world.fired.is_empty());
        assert_eq!(world.turned, vec![(1, 9)]);
    }

    /// ...and once it IS turned, the same body fires rather than turning again.
    #[test]
    fn a_turned_body_fires_and_does_not_turn_again() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
        assert_eq!(world.fired, vec![(1, 9)]);
        assert!(
            world.turned.is_empty(),
            "a body already on target must not queue a rotation"
        );
    }

    /// The gate is checked BEFORE the line of fire, not after: a body that is neither turned nor
    /// able to fire turns, rather than falling through to the approach.
    #[test]
    fn the_angle_is_checked_before_the_line_of_fire() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.turned_onto_target = false;
            s.aimed_at_target = false;
        });
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Turn { body: 1, target: 9 }));
        // Not the approach -- that is the branch this one is ordered ahead of.
        assert!(world.approached.is_empty());
    }

    /// With no line of fire an ASSAULT body walks toward its target instead of shooting -- the
    /// engine's own "|A|thinkAttack: подойдем поближе".
    #[test]
    fn an_assault_body_without_a_line_of_fire_approaches_instead() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| {
            s.aimed_at_target = false;
            s.assault = true;
        });
        let mut side = AiSide::new(2);
        // `thinkFixed` spends the first frame putting the node into `thinkAttack` -- see
        // `AssaultNode::tick_fixed`, which reproduces the engine's own "sets state 2 and then keeps
        // thinking". The approach is what the frame AFTER that does.
        side.tick(&mut world);
        assert_eq!(side.assault_state_of(1), Some(AssaultState::Attack));
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Approach { body: 1, target: 5 }));
        assert!(world.fired.is_empty());
        assert_eq!(world.approached, vec![(1, 5)]);
    }

    /// ⭐ KDR-113 (b): ОТКАЗ выстрела при живом маршруте — то же «подойдем поближе»: первый
    /// отказ честно падает к подходу, ход не сдаётся.
    #[test]
    fn a_first_refused_shot_still_approaches_instead_of_giving_up() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.refuse_fire.insert(1);
        world.sensed.entry(1).and_modify(|s| {
            s.assault = true;
            s.route_to_target = true;
        });
        let mut side = AiSide::new(2);
        side.tick(&mut world); // thinkFixed -> Attack
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Approach { body: 1, target: 5 }));
        assert_eq!(world.approached, vec![(1, 5)]);
    }

    /// ⭐ KDR-113 (b): повторный отказ выстрела В ТОМ ЖЕ ХОДУ — ход сдан. Прежнее падение к
    /// `None` держало кадр до сторожа бюджета и складывало ходы в живой цикл «топчется
    /// туда-сюда» (Лорис на h_house).
    #[test]
    fn a_second_refused_shot_in_one_turn_gives_the_turn_up() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.refuse_fire.insert(1);
        world.sensed.entry(1).and_modify(|s| {
            s.assault = true;
            s.route_to_target = true;
        });
        let mut side = AiSide::new(2);
        side.tick(&mut world); // thinkFixed -> Attack
        side.begin_turn();
        let first = side.tick(&mut world);
        assert_eq!(first.acted, Some(Act::Approach { body: 1, target: 5 }));
        // Кадр после подхода: выстрел отказывает ВТОРОЙ раз за ход.
        let second = side.tick(&mut world);
        assert_eq!(second.acted, Some(Act::GaveUp { body: 1 }));
        assert!(
            second.done,
            "сдавший ход тело не держит: сторона должна доиграться"
        );
    }

    /// M12: **the same setup on a FIXED body must not produce a walk at the target.**
    ///
    /// `sub_59CEB0`'s code-`1` branch ("нет линии огня - добавляем врага в список игнорирования")
    /// contains no routing call at all; its only two routing calls (`0x0059d353 call 0x55c2e0` and
    /// `0x0059d36a call 0x5b81b0`) sit inside the comparator block, which walks to a chosen CELL
    /// and not to the enemy. The straight approach this port used to give the fixed class was
    /// invented, and this test fails the moment it comes back.
    #[test]
    fn a_fixed_body_never_walks_at_its_target() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| {
            s.aimed_at_target = false;
            s.route_to_target = true;
            s.assault = false;
        });
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_ne!(
            tick.acted,
            Some(Act::Approach { body: 1, target: 5 }),
            "FixedEnemyNode has no walk-at-the-target anywhere in thinkAttack"
        );
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(world.approached.is_empty());
    }

    /// KDR-131 волна D: гранатная ветка thinkAttack штурмовика (`5A5B10:375-381`) — гейт прошёл
    /// (`sub_5B7900` && (`v79 == 0` || `sub_5B4310`)) → бросок, а не выстрел и не сближение.
    #[test]
    fn an_assault_grenadier_throws_when_the_gate_passes() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| {
            s.aimed_at_target = false; // как в живой сцене: бросок не ждёт ствольной наводки
            s.assault = true;
        });
        world.grenade_armed.insert(1);
        let mut side = AiSide::new(2);
        side.tick(&mut world); // thinkFixed -> Attack
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 5 }));
        assert_eq!(
            world.grenade_asked,
            vec![1],
            "гейт спрошен ровно раз за кадр"
        );
        assert_eq!(world.fired, vec![(1, 5)], "бросок — это следующий fire");
        assert!(
            world.approached.is_empty(),
            "сближения при живой гранате нет"
        );
    }

    /// ...а провал ГЕЙТА (`v79 != 0` и граната никого второго не накрывает) — честное падение
    /// к обычному выстрелу тем же кадром; `sub_5B77E0`-хвост вернул оружие в руки.
    #[test]
    fn a_failed_grenade_gate_falls_through_to_the_shot() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| {
            s.assault = true;
        });
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 5 }));
        assert_eq!(world.grenade_asked, vec![1]);
        assert_eq!(world.fired, vec![(1, 5)]);
    }

    /// Гейт прошёл, но бросок не состоялся (`sub_5B71A0 == 0`, в т.ч. «небезопасно»
    /// `sub_5B5E50`) — `*(this+12) = 3`: ход сдан, к выстрелу/сближению ветка НЕ падает.
    #[test]
    fn a_refused_throw_ends_the_assault_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| {
            s.assault = true;
        });
        world.grenade_armed.insert(1);
        world.refuse_fire.insert(1);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(tick.holding == 0, "фаза 3 — тело сыграло");
        assert!(world.approached.is_empty());
    }

    /// Фиксированный лист гранатной ветки не имеет вовсе (`sub_59CEB0` её не зовёт) —
    /// гейту его не спрашивают.
    #[test]
    fn a_fixed_body_is_never_asked_for_the_grenade_gate() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        let mut side = AiSide::new(2);
        let _ = side.tick(&mut world);
        let _ = side.tick(&mut world);
        assert!(world.grenade_asked.is_empty());
        assert_eq!(world.fired.len(), 2, "стреляет как стрелял");
    }

    /// M12: a fixed body DOES walk -- to the cell `FixedHexComparator` picked.
    ///
    /// P1-11 moved this to the SECOND turn, which is where the engine has it: on the turn a target
    /// first appears the choice belongs to `thinkBase` (`sub_59D950`), and `thinkBase` skips it
    /// entirely when the body can already hit from where it stands. `thinkAttack`'s own block --
    /// the one this test is about, the one that always uses `sub_5B30F0` -- runs on the turns after
    /// that. See `AiSide::comparator_for`.
    #[test]
    fn a_fixed_body_walks_to_the_cell_its_comparator_chose() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.offer_reposition.insert(1);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        assert!(world.reposition_calls.is_empty(), "it can hit from here");
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Reposition { body: 1, target: 5 }));
        assert_eq!(world.reposition_calls, vec![(1, 5)]);
        assert_eq!(world.reposition_kinds, vec![HexComparatorKind::Fixed]);
        assert_eq!(
            world.fired.len(),
            1,
            "one shot on the first turn, and the cell chosen before the second's"
        );
    }

    /// ...and on the turn the target FIRST appears it is `thinkBase` that chooses, with the
    /// comparator its own branch picked -- but only if the body cannot already hit.
    #[test]
    fn the_first_turn_of_a_fight_is_think_bases_choice_and_only_when_it_cannot_shoot() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.target_in_weapon_range = false);
        world.offer_reposition.insert(1);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Reposition { body: 1, target: 5 }));
        assert_eq!(
            world.reposition_kinds,
            vec![HexComparatorKind::Assault],
            "|F|thinkBase: я увидел врага! -> sub_5B30D0"
        );
    }

    /// `sub_5B6130` -- a guard that can already hit does not leave its post, and the turn's one
    /// opportunity is spent all the same, so `thinkAttack` does not choose in the same turn either.
    #[test]
    fn a_guard_that_can_already_shoot_never_chooses_a_cell_that_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.offer_reposition.insert(1);
        let mut side = AiSide::new(2);
        assert_eq!(
            side.tick(&mut world).acted,
            Some(Act::Fire { body: 1, target: 5 })
        );
        assert_eq!(
            side.tick(&mut world).acted,
            Some(Act::Fire { body: 1, target: 5 })
        );
        assert!(
            world.reposition_calls.is_empty(),
            "thinkBase set the phase to 2, so thinkAttack's block is closed for this turn"
        );
    }

    /// ...and only ONCE per turn -- the engine's block is gated on `*(this+12) == 1` and the block
    /// itself writes `2` there. A second frame of the same turn shoots instead of asking again.
    #[test]
    fn the_firing_cell_is_chosen_once_per_turn_and_again_after_it_ends() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        // Out of range, so `thinkBase` really does choose on the first turn.
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.target_in_weapon_range = false);
        world.offer_reposition.insert(1);
        let mut side = AiSide::new(2);

        assert_eq!(
            side.tick(&mut world).acted,
            Some(Act::Reposition { body: 1, target: 5 })
        );
        side.tick(&mut world);
        assert_eq!(world.reposition_calls, vec![(1, 5)], "asked exactly once");

        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(
            world.reposition_calls,
            vec![(1, 5), (1, 5)],
            "a new turn re-opens the choice"
        );
        assert_eq!(
            world.reposition_kinds,
            vec![HexComparatorKind::Assault, HexComparatorKind::Fixed],
            "thinkBase chose the first, thinkAttack the second"
        );
    }

    /// A comparator that picks the cell the body already occupies is not a failure: the engine's
    /// `jne` is simply not taken and the pass falls through to turning and shooting in the SAME
    /// frame. So a refused reposition must still let the body fire that frame.
    #[test]
    fn staying_on_the_chosen_cell_falls_straight_through_to_the_shot() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        let mut side = AiSide::new(2);
        // Turn one is `thinkBase`'s; `thinkAttack`'s own block opens on turn two.
        side.tick(&mut world);
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert_eq!(world.reposition_calls, vec![(1, 5)], "it WAS asked");
        assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 5 }));
    }

    /// An assault body is never asked where to stand: its own comparator's body is unread, so
    /// wiring it to the fixed one would be an invention. `assert_ne!`-grade, because "asked and
    /// refused" and "not asked" look identical from the act alone.
    #[test]
    fn an_assault_body_is_never_asked_for_a_firing_cell() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| s.assault = true);
        world.offer_reposition.insert(1);
        let mut side = AiSide::new(2);
        // Same two-frame shape as the approach test above: frame one only puts the node in
        // `thinkAttack`.
        side.tick(&mut world);
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert!(
            world.reposition_calls.is_empty(),
            "the step that would call it, sub_5A5730, is unread -- see Inputs::repositioning"
        );
        assert_ne!(tick.acted, Some(Act::Reposition { body: 1, target: 5 }));
    }

    /// P1-11/P1-17: the classes must ask for different things, and one of the four must not be
    /// asked at all. If the wiring ever collapses to one answer, every formula test still passes
    /// and this is the only thing that fails.
    #[test]
    fn each_leaf_class_asks_for_its_own_comparator() {
        let cases = [
            // (patrols, tech, expected)
            (false, false, Some(HexComparatorKind::Assault)),
            // P1-17: `patrol` -> `sub_5B31A0`, `patroltech` -> `sub_5B31C0`. Both were `None`
            // while the candidate set was believed undecodable; it is `sub_5B47D0` on the CURRENT
            // cell with the radius of `ai_node::walk_candidate_radius`.
            (true, false, Some(HexComparatorKind::Patrol)),
            (true, true, Some(HexComparatorKind::WalkingTech)),
            // `fixedtech` -- the one enemy class with no caller of `sub_5B48A0` anywhere in it.
            (false, true, None),
        ];
        for (patrols, tech, expected) in cases {
            let mut world = FakeWorld::armed_and_aimed(&[1], 5);
            world.sensed.entry(1).and_modify(|s| {
                s.patrols = patrols;
                s.tech = tech;
                // Out of range from here, so `thinkBase` reaches its comparator at all.
                s.target_in_weapon_range = false;
            });
            world.offer_reposition.insert(1);
            let mut side = AiSide::new(2);
            side.tick(&mut world);
            assert_eq!(
                world.reposition_kinds.first().copied(),
                expected,
                "patrols={patrols} tech={tech}"
            );
        }
    }

    /// ⭐ The check recon asked for, at the seam rather than in the formula: a patrol body and a
    /// stationary one sensing the same enemy from the same distance must NOT come out of this the
    /// same way. They differ in one `Sensed` field, so nothing but the class can account for it.
    ///
    /// The predicates' own half of this check is
    /// `ai_node::tests::a_patrol_and_a_stationary_body_choose_opposite_cells`, which shows the two
    /// walking to opposite ends of the same disc.
    #[test]
    fn a_patrol_and_a_stationary_guard_do_not_choose_alike() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 5);
        world.sensed.entry(2).and_modify(|s| s.patrols = true);
        // Neither can engage from where it stands -- otherwise `sub_5B6130` sends the guard
        // straight to `thinkAttack` and no cell is chosen at all. It also means each plays its turn
        // out right after choosing, so the second body gets its frame.
        for body in [1, 2] {
            world.sensed.entry(body).and_modify(|s| {
                s.target_in_weapon_range = false;
                s.aimed_at_target = false;
            });
            world.offer_reposition.insert(body);
        }
        let mut side = AiSide::new(2);
        for _ in 0..8 {
            if side.tick(&mut world).done {
                break;
            }
        }
        // P1-17: the patrol IS asked now, and with its own predicate. Before, it was not asked at
        // all -- which made this test pass for the wrong reason.
        assert_eq!(world.reposition_calls, vec![(1, 5), (2, 5)]);
        assert_eq!(
            world.reposition_kinds,
            vec![HexComparatorKind::Assault, HexComparatorKind::Patrol],
            "the guard rates cells like an assault one; the patrol like a patrol"
        );
    }

    /// KDR-131, Этап 1: "нет линии огня - добавляем врага в список игнорирования"
    /// (`sub_59CEB0`'s interrupt-`1` branch). A body that cannot fire at the first visible enemy
    /// puts it into the node's ignore list and RE-FOCUSES on the next one instead of giving the
    /// turn up -- the frame reports [`Act::Retarget`], the node stays in `Attack`, and the shot
    /// lands on the second enemy the following frame.
    #[test]
    fn a_body_without_a_line_retargets_the_next_visible_enemy() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.aimed_at_target = false);
        // Two visible enemies; only the second one can be fired at.
        world.visible = vec![9, 10];
        world.aimed_bodies.insert(10);
        world.stands_on.insert(9, 900);
        world.stands_on.insert(10, 1000);
        let mut side = AiSide::new(2);

        // Frame 1: the focus is 9, the line of fire is refused, the ignore list takes it.
        let first = side.tick(&mut world);
        assert_eq!(
            first.acted,
            Some(Act::Retarget {
                body: 1,
                ignored: 9
            }),
            "the frame reports a retarget, not a give-up"
        );
        assert!(!first.done, "a retargeting body holds the turn");
        assert_eq!(
            side.state_of(1),
            Some(State::Attack),
            "the node stays in thinkAttack"
        );
        match side.node_of(1) {
            Some(Node::Fixed(node)) => {
                assert_eq!(
                    node.ignored_targets(),
                    &[9],
                    "the ENTITY goes into the list, as sub_576700 pushes it"
                );
            }
            other => panic!("expected the fixed leaf, got {other:?}"),
        }

        // Frame 2: the focus moved to 10, whose line is clear -- the shot lands on IT.
        let second = side.tick(&mut world);
        assert_eq!(
            second.acted,
            Some(Act::Fire {
                body: 1,
                target: 10
            })
        );
        assert_eq!(
            world.fired,
            vec![(1, 10)],
            "the SECOND enemy is shot, not the first"
        );
    }

    /// KDR-131: the same branch with NO next target. ⚠️ KDR-147/D6 ОБНОВЛЁН по аудиту §2.1
    /// (`docs/audit/2026-09-12-ai-inventory-finish.md`): `sub_5B60F0` — «человек и сидит», а не
    /// «есть MP». СТОЯЩЕЕ тело (кадр 1 уводит фокус на второго врага, кадр 2 исчерпывает
    /// ignore-набор) попадает в ветку завершения: ход сыгран, список НЕ чистится — её чистит
    /// только да-ветка (сидит) и ретейк.
    #[test]
    fn a_standing_body_with_nowhere_to_retarget_keeps_the_list_and_gives_up() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.aimed_at_target = false);
        // Two visible enemies, NEITHER with a line of fire: frame 1 retargets off 9, frame 2
        // stands before the exhausted set.
        world.visible = vec![9, 10];
        let mut side = AiSide::new(2);

        let first = side.tick(&mut world);
        assert_eq!(
            first.acted,
            Some(Act::Retarget {
                body: 1,
                ignored: 9
            }),
            "precondition: the set is down to one enemy"
        );

        let tick = side.tick(&mut world);
        assert!(tick.done, "a STANDING body takes the completion branch");
        assert_eq!(world.fired, Vec::<(usize, usize)>::new());
        assert!(
            world.stood_up.is_empty(),
            "стоящее тело не встаёт: да-ветка 5B60F0 про сидящих"
        );
        match side.node_of(1) {
            Some(Node::Fixed(node)) => {
                assert_eq!(
                    node.ignored_targets(),
                    &[9],
                    "ветка завершения список НЕ чистит: чистит её только да-ветка (сидит)"
                );
            }
            other => panic!("expected the fixed leaf, got {other:?}"),
        }
    }

    /// KDR-147/D6, приёмка аудита §2.1: одинаковые оружие/цель/MP, разная стойка — разные
    /// выходы. Исчерпанный ignore-набор (кадр 1 — retarget, кадр 2 — набор пуст): СИДЯЩЕЕ тело
    /// встаёт (`sub_5B6D80`), чистит ignore и повторяет попытку; СТОЯЩЕЕ — завершает ход с
    /// сохранённым списком. `can_act` у обоих одинаков и роли не играет.
    #[test]
    fn same_mp_but_different_stance_gives_different_outcomes() {
        let build = || {
            let mut world = FakeWorld::armed_and_aimed(&[1], 9);
            world
                .sensed
                .entry(1)
                .and_modify(|s| s.aimed_at_target = false);
            world.visible = vec![9, 10];
            world
        };

        // Сидит: встать (`5B6D80`), очистить ignore, продолжить попытку.
        let mut world = build();
        world.sensed.entry(1).and_modify(|s| s.is_sitting = true);
        world.stand_up_ok = true;
        let mut side = AiSide::new(2);
        let first = side.tick(&mut world);
        assert_eq!(
            first.acted,
            Some(Act::Retarget {
                body: 1,
                ignored: 9
            }),
            "precondition: the set is down to one enemy"
        );
        let tick = side.tick(&mut world);
        assert_eq!(
            tick.acted,
            Some(Act::StandUp { body: 1 }),
            "сидящее тело встаёт — 5B6D80, а не ветка завершения"
        );
        assert!(!tick.done, "ход продолжается: попытка повторяется");
        match side.node_of(1) {
            Some(Node::Fixed(node)) => {
                assert!(
                    node.ignored_targets().is_empty(),
                    "да-ветка 5B60F0 чистит ignore перед повторной попыткой"
                );
            }
            other => panic!("expected the fixed leaf, got {other:?}"),
        }
        // Цикл затухает сам: встав, тело снова перебирает набор, но второй раз уже не встаёт —
        // стоит, и исчерпанный набор завершает ход.
        let mut stood_twice = false;
        for _ in 0..8 {
            if side.tick(&mut world).done {
                break;
            }
            if world.stood_up.len() > 1 {
                stood_twice = true;
            }
        }
        assert!(!stood_twice, "вставание — ровно одно за кадр-цикл");
        assert_eq!(world.stood_up, vec![1]);

        // Стоит (та же рука, та же цель, тот же запас MP): ветка завершения, без вставания.
        let mut world = build();
        let mut side = AiSide::new(2);
        let first = side.tick(&mut world);
        assert_eq!(
            first.acted,
            Some(Act::Retarget {
                body: 1,
                ignored: 9
            })
        );
        let tick = side.tick(&mut world);
        assert!(tick.done, "стоящее тело завершает ход без вставания");
        assert!(world.stood_up.is_empty());
    }

    /// KDR-131 хвост (B6): не-да ветка `sub_5B60F0` — `sub_5B6D30`: игнор-набор исчерпан,
    /// боец НЕ сидит → сесть и сдать ход (`phase = 3`, [`Act::SitDown`]). Вставания нет,
    /// список не чищается — как и прежде; садится тот же кадр.
    #[test]
    fn a_standing_guard_sits_when_its_ignore_set_is_exhausted() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.aimed_at_target = false);
        world.visible = vec![9, 10];
        let mut side = AiSide::new(2);

        let first = side.tick(&mut world);
        assert_eq!(
            first.acted,
            Some(Act::Retarget {
                body: 1,
                ignored: 9
            }),
            "precondition: the set is down to one enemy"
        );
        let tick = side.tick(&mut world);
        assert!(tick.done, "фаза 3 — ход сдан, как у движка");
        assert_eq!(
            tick.acted,
            Some(Act::SitDown { body: 1 }),
            "sub_5B6D30: не сидит — сесть на исходе"
        );
        assert_eq!(world.sat_down, vec![1]);
        assert_eq!(
            side.node_of(1).map(|n| n.state()),
            Some(NodeState::Fixed(State::Attack)),
            "состояние не меняется: сесть и стоять в thinkAttack"
        );
    }

    /// KDR-131 хвост (B6): `Fixed::thinkAttack` садится ПЕРЕД выстрелом (`sub_5B6D30`
    /// после пройденной проверки угла, перед `sub_5B6CA0`/`sub_5B71A0`) — «стреляет сидя».
    #[test]
    fn a_fixed_guard_sits_before_firing() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        let mut side = AiSide::new(2);
        // Кадр 1 — reposition (выбор клетки стационарного листа), кадр 2 — доворот готов и
        // выстрел; присед — на том же кадре, что и выстрел.
        let _ = side.tick(&mut world);
        let second = side.tick(&mut world);
        assert_eq!(second.acted, Some(Act::Fire { body: 1, target: 9 }));
        // Каждый выстрел штурмует только после `sub_5B6D30` того же прохода: сколько
        // выстрелов, столько и приседов.
        assert_eq!(
            world.sat_down.len(),
            world.fired.len(),
            "5B6D30 перед каждым 5B71A0"
        );
        assert!(!world.fired.is_empty());
    }

    /// KDR-131 хвост: осанка штурмовика по здоровью (`sub_5A5B10`, `[ДИЗ]`) — вопрос миру
    /// звучит на прицелившемся проходе, ПОСЛЕ доворота и до гранатной ветки/выстрела.
    #[test]
    fn an_assault_picks_its_stance_by_health_before_arming() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.assault = true);
        let mut side = AiSide::new(2);
        // Кадр 1: thinkFixed ставит узел в thinkAttack (тот же паттерн, что у гранатных
        // тестов волны D: begin_turn + второй кадр — attack_chain штурмовика).
        side.tick(&mut world);
        side.begin_turn();
        let second = side.tick(&mut world);
        assert_eq!(second.acted, Some(Act::Fire { body: 1, target: 9 }));
        assert_eq!(world.health_stanced, vec![1], "stance-by-health asked");
        assert_eq!(world.grenade_asked, vec![1], "гейт гранаты — после осанки");
        assert_eq!(world.fired, vec![(1, 9)]);
    }

    /// KDR-131 хвост: у `assaulttech` атаки — тело `sub_5AB170`, а не `sub_5A5B10`: ни
    /// осанки по здоровью, ни гранатного гейта. Узел тот же (`AssaultEnemyNode`).
    #[test]
    fn assaulttech_neither_stances_by_health_nor_arms_grenades() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.assault = true;
            s.assault_tech = true;
        });
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        side.begin_turn();
        side.tick(&mut world);
        assert!(
            world.health_stanced.is_empty(),
            "у 5AB170 нет осанки по здоровью"
        );
        assert!(world.grenade_asked.is_empty(), "у 5AB170 нет гейта гранаты");
        assert!(!world.fired.is_empty(), "стреляет без обеих веток");
    }

    /// KDR-147/D6: мир, который отказал во вставании, не крутит кадр впустую — тело доигрывает
    /// ход ([`Act::GaveUp`]), как у всякого отказа мира.
    #[test]
    fn a_world_that_refuses_the_stand_up_ends_the_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.aimed_at_target = false)
            .and_modify(|s| s.is_sitting = true);
        world.visible = vec![9, 10];
        world.stand_up_ok = false;
        let mut side = AiSide::new(2);

        let first = side.tick(&mut world);
        assert_eq!(
            first.acted,
            Some(Act::Retarget {
                body: 1,
                ignored: 9
            }),
            "precondition: the set is down to one enemy"
        );
        let tick = side.tick(&mut world);
        assert!(tick.done, "отказанный подъём доигрывает ход");
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert_eq!(
            world.stood_up,
            vec![1],
            "попытка встать была, но не удалась"
        );
    }

    /// KDR-131, Этап 2: the event-`6` handler `sub_59CDC0` -- a shot ON the body or within 5.0 of
    /// it writes `2` into the idle counter, so the very next `thinkBase` reaches `++counter >= 3`
    /// and sweeps AT ONCE instead of after its two quiet turns. An assault body does NOT do this:
    /// its own event-`6` handler raises the shot-at flag instead.
    #[test]
    fn a_shot_near_a_stationary_body_sweeps_on_the_next_think_base() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.route_to_target = false;
            s.at_home = true;
            s.shot_fired_nearby = true;
        });
        let mut side = AiSide::new(2);

        side.tick(&mut world);
        assert_eq!(
            side.state_of(1),
            Some(State::LookRound),
            "пора оборачиваться: the shot put the counter on the threshold"
        );
    }

    /// KDR-131, Этап 2: the codes `4`/`5` handler -- "сработала реакция или увидел нового врага"
    /// runs `sub_473D30(this+22)` BEFORE the retake, so a list built in this turn does not
    /// survive a reaction.
    #[test]
    fn a_reaction_clears_the_ignore_list() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.aimed_at_target = false);
        // Two visible enemies, NEITHER with a line of fire: frame 1 retargets off 9.
        world.visible = vec![9, 10];
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        match side.node_of(1) {
            Some(Node::Fixed(node)) => {
                assert_eq!(
                    node.ignored_targets(),
                    &[9],
                    "precondition: the retarget took"
                );
            }
            other => panic!("expected the fixed leaf, got {other:?}"),
        }

        // The reaction: the SAME frame's inputs carry code `4` (the engine writes it into the
        // node's interrupt field while the walk plays). The list is cleared.
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.target = None)
            .and_modify(|s| s.aimed_at_target = false);
        let mut node = match side.node_of(1) {
            Some(Node::Fixed(node)) => node,
            other => panic!("expected the fixed leaf, got {other:?}"),
        };
        node.push_ignored(77);
        use crate::logic::activity::Interrupt;
        node.tick(&Inputs {
            in_combat: true,
            has_usable_weapon: true,
            target_found: true,
            can_act: true,
            interrupt: Interrupt::Reaction,
            ..Default::default()
        });
        assert!(
            node.ignored_targets().is_empty(),
            "sub_473D30(this+22): the reaction wipes the list"
        );
    }

    /// KDR-131, Этап 3: `thinkMedkitTake` -- `thinkBase`'s `sub_5B8840(this+64)` arm parks the
    /// node in state `7` with the item cell on it, the shared helper walks the body there, and
    /// the arrival calls `sub_5B64B0` ("возьмем, если сможем") before the node moves on to
    /// `Return2Base`. The case used to be named "PursueLastSeen"; the handler's own strings say
    /// otherwise.
    #[test]
    fn a_kit_site_walks_the_guard_to_the_item_and_takes_it() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.route_to_target = false;
            s.at_home = true;
            s.kit_site = Some(400);
        });
        world.stands_on.insert(1, 100);
        world.take_kit_ok = true;
        let mut side = AiSide::new(2);

        let first = side.tick(&mut world);
        assert_eq!(side.state_of(1), Some(State::KitTake));
        assert_eq!(first.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(
            world.walked_to,
            vec![(1, 400)],
            "the walk goes to the ITEM cell"
        );

        // Arrived: the pickup is attempted and the node moves on to Return2Base either way.
        world.stands_on.insert(1, 400);
        world.walked_to.clear();
        let second = side.tick(&mut world);
        assert_eq!(
            second.acted,
            Some(Act::TakeKit {
                body: 1,
                taken: true
            })
        );
        assert_eq!(world.kits_taken, vec![(1, 400)]);
        assert_eq!(
            side.state_of(1),
            Some(State::Return2Base),
            "the dispatcher's return-0 arm: state 3, thinkReturn2Base"
        );
    }

    /// KDR-131 волна C: state `7` штурмовика (`sub_5A6F40`) — общий ходячий помощник
    /// `sub_5B8230(this+72)`: узел ДЕРЖИТ кадр, пока `act` ведёт тело к chase-клетке, на
    /// прибытии — подбор (`sub_5B64B0`) и выход в thinkFixed. Прежняя проводка отвечала за
    /// помощника константой «уже закончил», и тело рапортовало `GaveUp`, ни разу не шагнув.
    ///
    /// Естественный вход в state 7: погоня сдалась НА клетке (`thinkPursuit` пишет только
    /// `state = 0`, память `+72` НЕ чистит), и следующий thinkFixed видит «клетка помнится,
    /// маршрут есть». Мы уже на ней — помощник отвечает «0» первым же кадром.
    #[test]
    fn the_assault_wait_state_walks_to_the_chase_cell_and_takes_on_arrival() {
        let mut world = assault_world(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.route_to_target = true;
            s.shot_at = true;
        });
        world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 42);
        world.take_kit_ok = true;
        let mut side = AiSide::new(2);

        // Кадр 1: триггер «в меня стреляли» -> Pursuit, память = 42, ходьба.
        let first = side.tick(&mut world);
        assert_eq!(side.assault_state_of(1), Some(AssaultState::Pursuit));
        assert_eq!(first.acted, Some(Act::Pursue { body: 1, cell: 42 }));

        // Кадр 2: стоим на 42 — погоня сдалась в thinkFixed, память жива.
        world.stands_on.insert(1, 42);
        world.sensed.entry(1).and_modify(|s| s.shot_at = false);
        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(side.assault_state_of(1), Some(AssaultState::Fixed));

        // Кадр 3: thinkFixed видит «+42 помнится, маршрут есть» -> WaitMove; act на той же
        // клетке выполняет хвост помощника: подбор `sub_5B64B0` и `state = 0`.
        side.begin_turn();
        let third = side.tick(&mut world);
        assert_eq!(
            third.acted,
            Some(Act::TakeKit {
                body: 1,
                taken: true
            })
        );
        assert_eq!(world.kits_taken, vec![(1, 42)]);
        assert_eq!(
            side.assault_state_of(1),
            Some(AssaultState::Fixed),
            "sub_5A6F40: «0» помощника пишет thinkFixed, а не «на пост»"
        );
    }

    /// KDR-131 волна C: радиус «я увидел врага!» — аргумент КЛАССА: гвардия (`thinkBase`,
    /// своя цель) кричит на 34.0 (`0x697c20`), штурмовик (`thinkFixed`) — на 22.0
    /// (`0x697c3c`). Приёмка спеки §2.1: «радиусы 34.0/22.0 — тестами на константы».
    #[test]
    fn the_alert_radius_is_the_speakers_own_constant() {
        let mut fixed_world = FakeWorld::armed_and_aimed(&[1], 5);
        let mut fixed_side = AiSide::new(2);
        fixed_side.tick(&mut fixed_world);
        assert_eq!(fixed_world.alerted, vec![(1, 5)]);
        assert_eq!(
            fixed_world.alert_ranges,
            vec![crate::logic::ai_node::AI_ALERT_RANGE_FIXED],
            "|F|thinkBase broadcasts at 34.0"
        );

        let mut assault_world = FakeWorld::armed_and_aimed(&[1], 5);
        assault_world
            .sensed
            .entry(1)
            .and_modify(|s| s.assault = true);
        let mut assault_side = AiSide::new(2);
        assault_side.tick(&mut assault_world);
        assert_eq!(assault_world.alerted, vec![(1, 5)]);
        assert_eq!(
            assault_world.alert_ranges,
            vec![crate::logic::ai_node::AI_ALERT_RANGE_ASSAULT],
            "|A|thinkFixed broadcasts at 22.0"
        );
    }

    /// KDR-131 волна C: доклад ГРУППЫ (`sub_5B4AC0` нашёл, не своё зрение) не рассылается
    /// повторно — врага увидел кто-то другой, его «я увидел» уже разошлось; гвардия лишь
    /// берёт цель на прицел (`|F|thinkBase: моя команда засекла врага!`).
    #[test]
    fn a_group_report_does_not_rebroadcast() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.group_spotted_enemy = true);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        assert!(world.alerted.is_empty());
        assert_eq!(side.state_of(1), Some(State::Attack), "но цель взята");
    }

    /// KDR-108: an IN-RANGE patrol body is asked all the same, and on EVERY turn.
    ///
    /// This is the exact spot where the port used to diverge from the engine: `comparator_for`
    /// answered `None` for a patrol body that could already shoot, so the body stood and shot
    /// forever (`h_house`: loris at 2 units, the controllers at 15-16 -- five patrol rows that
    /// never took a step).
    ///
    /// The engine has no such gate. PROVED BY DISASSEMBLER, three sites:
    ///
    /// * `sub_59FD00` (`PatrolEnemyNode`'s pick-a-firing-cell, read whole) contains no
    ///   `sub_5B6130` call at all -- it floods the pass field, builds the budget disc around the
    ///   body's CURRENT cell, reduces with `sub_5B31A0` (the patrol comparator) and queues the
    ///   walk when the winner is not the body's own cell;
    /// * `sub_5A13D0` (`thinkPatrol`) calls it directly on the spotting turn --
    ///   `|P|thinkPatrol: я увидел врага!` (`0x696124`) is followed by `sub_596A40(..., 22.0)`
    ///   and then `sub_59FD00`, with state 1 / phase 2;
    /// * `sub_5A00D0` (`thinkAttack`) calls it in the `*(this+12) == 1` block --
    ///   `|P|thinkAttack: выбираем лучшую точку и идем в нее` (`0x696318`) -- which re-opens
    ///   every turn, so the re-pick is a per-turn habit, not a one-off.
    ///
    /// The gate itself (`sub_5B6130`) has exactly one caller in the image --
    /// `sub_59D950`, the STATIONARY leaf's `thinkBase` -- and the fixed class keeps it; see
    /// `comparator_for`'s own doc for the split.
    #[test]
    fn a_patrol_body_that_already_covers_the_target_repicks_its_cell_every_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| s.patrols = true);
        // `target_in_weapon_range` stays TRUE -- that is the whole point: in range, and the
        // engine's patrol node still re-picks its cell.
        world.offer_reposition.insert(1);
        let mut side = AiSide::new(2);

        let first = side.tick(&mut world);
        assert_eq!(
            world.reposition_calls,
            vec![(1, 5)],
            "an in-range patrol body must still be asked where to stand"
        );
        assert_eq!(
            world.reposition_kinds,
            vec![HexComparatorKind::Patrol],
            "sub_59FD00 installs sub_5B31A0, whatever the range"
        );
        assert_eq!(
            first.acted,
            Some(Act::Reposition { body: 1, target: 5 }),
            "the walk is this frame's act -- it precedes the shot"
        );

        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(
            world.reposition_calls,
            vec![(1, 5), (1, 5)],
            "sub_5A00D0's phase-1 block re-opens every turn"
        );
        assert_eq!(
            world.reposition_kinds,
            vec![HexComparatorKind::Patrol, HexComparatorKind::Patrol]
        );
    }

    /// An UNARMED body plays out instead of parking in `WeaponSearch` forever -- the trap a live
    /// run walked into, with the whole civilian side held by the frame budget.
    #[test]
    fn an_unarmed_body_gives_up_instead_of_searching_for_a_weapon_forever() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| {
            s.has_usable_weapon = false;
        });
        let mut side = AiSide::new(8);
        let tick = side.tick(&mut world);
        // `thinkBase` sends an unarmed body to `WeaponSearch` on its very first tick, and the act
        // that follows in the SAME frame is the one that stops it parking there.
        assert_eq!(side.state_of(1), Some(State::WeaponSearch));
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(tick.done);
        assert!(!tick.exhausted, "and not by the frame budget either");
    }

    /// A body the world refuses BOTH actions for is declared played out rather than holding the
    /// turn -- this module's own divergence, and the one that keeps a turn from hanging.
    #[test]
    fn a_body_that_can_neither_shoot_nor_walk_gives_up_and_the_turn_ends() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.refuse_fire.insert(1);
        world.refuse_approach.insert(1);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(tick.done, "the side must not hold the turn on a stuck body");
        assert!(!tick.exhausted, "and not by running out of frames either");
    }

    /// While a body is walking, nothing acts: the node is still ticked but the machine is not
    /// entered (`previous_action_busy`), so the frame passes without a shot.
    ///
    /// KDR-131 волна F1.1 (G3): busy — пер-тельный вопрос (`sub_5B8750` читает слот `+0x10`
    /// КОНКРЕТНОГО узла; у настоящего мира — [`AiWorld::activity_owner`] `== Some(body)`),
    /// не свойство мира. Здесь заняты оба ребёнка, поэтому кадр пуст.
    #[test]
    fn a_busy_body_blocks_the_frame_without_acting() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        for body in [1, 2] {
            world
                .sensed
                .entry(body)
                .and_modify(|s| s.previous_action_busy = true);
        }
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, None);
        assert!(!tick.done);
        assert!(world.fired.is_empty());
        assert!(world.approached.is_empty());
    }

    /// KDR-131 волна F1.1 (G3): ходьба ОДНОГО тела не замораживает решения другого.
    /// Тело 1 сыграло, его ходьба ещё играет (`activity_owner == Some(1)`); курсор стоит
    /// на теле 2, чей собственный слот пуст, — машина тела 2 вводится и тело действует.
    /// Прежний глобальный ответ (`activity_in_flight()`) морозил узел тела 2 из-за ходьбы
    /// тела 1; сценическая половина шва закреплена тестом `GameScene`'а на `activity_owner`.
    #[test]
    fn a_walking_body_does_not_freeze_other_nodes() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);
        // Тело 1 доигрывает; его активность (дописанная нога) ещё играет.
        side.tick(&mut world);
        world.activity_owner = Some(1);
        world
            .sensed
            .entry(2)
            .and_modify(|s| s.previous_action_busy = false);
        let tick = side.tick(&mut world);
        assert_eq!(
            tick.acted,
            Some(Act::Fire { body: 2, target: 9 }),
            "чужая ходьба не держит кадр курсорного ребёнка"
        );
        assert_eq!(world.fired, vec![(2, 9)]);
    }

    /// KDR-131 волна F1.2 (G2): курсор не откатывается за сыгравших детей. Тело 1 сыграло;
    /// кадр курсорного тела 2 держит ЕГО собственная активность — тело 1 при этом не
    /// спрашивается вовсе (sense не зовётся: оно позади курсора), и решение остаётся за
    /// курсорным ребёнком, сколько бы кадров ни прошло.
    #[test]
    fn the_cursor_does_not_fall_back_behind_done_children() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        world
            .sensed
            .entry(2)
            .and_modify(|s| s.previous_action_busy = true);
        let mut side = AiSide::new(2);
        side.tick(&mut world); // тело 1 доиграло, курсор -> тело 2
        assert_eq!(side.cursor(), 1);
        let asked_after_first = world.sense_asked.borrow().len();

        // Кадры ожидания тела 2: никто не действует, тело 1 не спрашивается.
        for _ in 0..3 {
            let tick = side.tick(&mut world);
            assert_eq!(tick.acted, None);
            assert!(!tick.done);
            assert_eq!(side.cursor(), 1, "курсор стоит на несыгравшем ребёнке");
        }
        assert_eq!(
            world.fired,
            vec![],
            "тело 1 не переигрывает: оно позади курсора"
        );
        assert_eq!(
            world.sense_asked.borrow().len() - asked_after_first,
            3,
            "спрашивается только курсорное тело, один раз за кадр"
        );
        assert!(
            world.sense_asked.borrow()[asked_after_first..]
                .iter()
                .all(|&b| b == 2),
            "и это тело 2, не сыгравшее тело 1"
        );
    }

    /// KDR-131 волна F1.2 (G2): порядок детей — порядок ВСТАВКИ (первое появление в
    /// `side_bodies`, ≙ спавн), не порядок номеров. У движка список строит конструктор;
    /// переиспользованный номер встаёт как новый ребёнок, и «сортировка по номерам» дала бы
    /// другой порядок решений. Красная проба: тела приходят `[5, 2]`, и первым играет 5.
    #[test]
    fn the_child_list_order_is_insertion_order_not_body_number() {
        let mut world = FakeWorld::armed_and_aimed(&[5, 2], 9);
        world.sensed.entry(5).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);

        assert_eq!(side.child_order(), &[], "до первого кадра список пуст");
        let first = side.tick(&mut world);
        assert_eq!(
            side.child_order(),
            &[5, 2],
            "порядок вставки, не сортировка номеров"
        );
        assert_eq!(
            first.acted, None,
            "тело 5 кадром своего «отходил»; тело 2 — следующий ребёнок"
        );
        let second = side.tick(&mut world);
        assert_eq!(
            second.acted,
            Some(Act::Fire { body: 2, target: 9 }),
            "первое действие стороны принадлежит телу 2, вставшему вторым"
        );
    }

    /// KDR-131 волна F1.2/F1.3: нога, закортавшая ходьбу, держит курсор на ребёнке, ПОКА
    /// играет его активность, — как у движка, где ходящий ребёнок и остаётся курсорным
    /// (пре-гейт `sub_5B8750` видит его занятый слот `+0x10`). Когда активность доиграла,
    /// тот же ребёнок завершается БЕЗ нового решения, и курсор уходит дальше.
    #[test]
    fn a_queued_walk_holds_the_cursor_until_the_activity_ends() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        world.next_draw = 42;
        // Активность тела 1 начинает играть в момент, когда нога закортавана ходьбу, —
        // завершение ребёнка держится, пока она играет.
        world.activity_owner = Some(1);
        let mut side = AiSide::new(2);

        // Кадр ноги: ходьба закортавана, но курсор ребёнка не отпустил.
        let leg = side.tick(&mut world);
        assert_eq!(leg.acted, Some(Act::Patrol { body: 1 }));
        assert!(!leg.done, "ходьба тела 1 держит ход");
        assert_eq!(side.cursor(), 0, "курсор стоит на ходящем ребёнке");

        // Кадры ожидания: ребёнок сыграл, но его активность играет — решение не повторяется.
        for _ in 0..2 {
            let waiting = side.tick(&mut world);
            assert!(!waiting.done);
            assert_eq!(side.cursor(), 0);
            assert_eq!(waiting.acted, None, "ходьба не переигрывается");
        }
        assert_eq!(world.draws.len(), 1);

        // Ходьба доиграла: тот же кадр завершает ребёнка и отдаёт следующий — телу 2.
        world.activity_owner = None;
        let resumed = side.tick(&mut world);
        assert_eq!(side.cursor(), 1, "тело 1 завершено тем же кадром");
        assert_eq!(side.completed_weight(), 1.0);
        assert_eq!(world.draws.len(), 1, "завершение без нового решения тела 1");
        assert_eq!(
            resumed.acted,
            Some(Act::Fire { body: 2, target: 9 }),
            "тело 2 получило свой кадр"
        );
        assert_eq!(world.walked_to, vec![(1, 42)]);
    }

    /// KDR-131 волна F1.3 (G1): reep с фиксапом курсора. Индекс снимаемого ребёнка МЕНЬШЕ
    /// курсора — курсор сдвигается влево, и следующий кадр достаётся следующему живому
    /// ребёнку, а не перескакивает через него.
    #[test]
    fn a_stopped_node_is_reaped_with_cursor_fixup() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2, 3], 9);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);
        side.tick(&mut world); // тело 1 доиграло, курсор = 1 (тело 2)
        assert_eq!(side.cursor(), 1);

        // Тело 1 (ПОЗАДИ курсора) умирает: reep вычёркивает его, курсор 1 -> 0.
        world.bodies = vec![2, 3];
        let tick = side.tick(&mut world);
        assert_eq!(side.child_order(), &[2, 3], "ребёнок снят и со списка");
        assert_eq!(side.cursor(), 0, "фиксап: индекс был меньше курсора");
        assert_eq!(
            tick.acted,
            Some(Act::Fire { body: 2, target: 9 }),
            "кадр достался телу 2, а не пропущен"
        );

        // Тело 2 доигрывает; курсор встаёт на тело 3 (индекс 1).
        world.sensed.entry(2).and_modify(|s| s.can_act = false);
        let middle = side.tick(&mut world);
        assert_eq!(middle.acted, None);
        assert_eq!(side.cursor(), 1);

        // Тело 3 (индекс == курсора) умирает: курсор ОСТАЁТСЯ на индексе — теперь это
        // хвост списка, ход доигран.
        world.bodies = vec![2];
        let last = side.tick(&mut world);
        assert_eq!(side.child_order(), &[2], "тело 3 снято");
        assert!(
            last.done,
            "== курсора: курсор указывает на следующего, то есть на хвост"
        );
        // F2.2: знаменатель сжался (1 ребёнок); числитель — накопитель, который уже
        // собрал вес ДОИГРАВШИХ детей и не уменьшается при reep'е — как `this+12`
        // у движка (sub_5969D0 ничего из него не вычитает). 2.0 == вес обоих доигравших.
        assert_eq!(last.fraction, 2.0);
    }

    /// A body with no target at all sees its leaf ask for a retry, which reports the turn played
    /// out on the very same frame -- `tick_base`'s own retry branch.
    #[test]
    fn a_body_with_no_target_plays_out_without_acting() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.target = None);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert!(tick.done);
        assert_eq!(tick.acted, None);
        assert_eq!(side.state_of(1), Some(State::Base));
    }

    /// The frame budget ends a turn that would otherwise never end, and SAYS it did -- a silent
    /// end would read exactly like a normal one.
    #[test]
    fn the_frame_budget_ends_a_turn_that_never_plays_out() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        // Permanently busy: the machine is never entered, so nothing is ever spent.
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.previous_action_busy = true);
        let mut side = AiSide::new(2);
        // M8.1: a side held off by an activity that IS playing gets the larger ceiling, so the
        // fifteen-second one must NOT fire anywhere along the way.
        for frame in 1..MAX_FRAMES_WHILE_ACTION_PLAYS {
            let tick = side.tick(&mut world);
            assert!(!tick.done, "frame {frame} must not end the turn");
            assert!(!tick.exhausted);
        }
        let last = side.tick(&mut world);
        assert!(last.done);
        assert!(last.exhausted, "the budget must announce itself");
    }

    /// M8.1's split, stated as its own fact: the two ceilings are different numbers, and the larger
    /// one is the one a waiting side gets.
    ///
    /// The opposite case -- a stall with NOTHING playing, cut at [`MAX_FRAMES_PER_TURN`] -- has no
    /// test because it is not reachable: every state whose handler declines to act either reports
    /// the turn played out on the spot (`Base`'s retry branch, `LookRound`'s step counter) or is
    /// declared played out by [`AiSide::act`]. The small ceiling is a backstop against a future
    /// state that does neither, and saying so is more honest than a test that arranges an
    /// impossible world to reach it.
    #[test]
    fn a_waiting_side_gets_the_larger_of_two_distinct_ceilings() {
        assert_eq!(MAX_FRAMES_PER_TURN, 900);
        assert_eq!(MAX_FRAMES_WHILE_ACTION_PLAYS, 5400);
    }

    /// `begin_turn` hands the turn back to bodies that played out, and KEEPS what their nodes
    /// remember -- a leaf's state outlives the turn in the original.
    #[test]
    fn begin_turn_clears_who_played_out_but_keeps_the_nodes() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);
        let first = side.tick(&mut world);
        assert!(first.done);
        assert_eq!(side.spent_count(), 1);
        let remembered = side.state_of(1);
        assert!(remembered.is_some());

        side.begin_turn();
        assert_eq!(side.spent_count(), 0);
        assert_eq!(
            side.state_of(1),
            remembered,
            "the node's own state must survive the turn boundary"
        );
    }

    /// The fraction is the MEAN over the side's bodies, not a sum -- a two-body side with one body
    /// finished reports exactly one half.
    ///
    /// F2.2 (G4): формула — `sub_557040`'s quotient: числитель = накопитель веса `this+12`
    /// (завершённый ребёнок принёс slot4 = 1.0, `sub_59AE10`) плюс доля курсорного ребёнка,
    /// знаменатель = число детей [`AiSide::order`].
    #[test]
    fn the_fraction_is_the_mean_over_the_sides_bodies() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        // Body 1 plays out on the first frame, body 2 keeps going.
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.fraction, 0.5);
        assert_eq!(
            side.completed_weight(),
            1.0,
            "slot4 доигравшего в накопителе"
        );
        assert!(!tick.done);
        assert_ne!(
            tick.fraction, 1.0,
            "one finished body is not a finished side"
        );

        // Ходьба курсорного ребёнка числитель не двигает: доля листа бинарная, играет — 0.0.
        world.activity_owner = Some(2);
        let walking = side.tick(&mut world);
        assert_eq!(
            walking.fraction, 0.5,
            "накопитель стоит, пока ребёнок играет"
        );
    }

    /// KDR-131 волна F2.2 (G4), красная проба: reep уменьшает ЗНАМЕНАТЕЛЬ — «остановленный
    /// ребёнок исчезает из slot4» (`sub_5969D0` вычёркивает его из списка детей, а
    /// `sub_557040` делит на вес корня). Накопитель `this+12` при этом не уменьшается:
    /// у движка из него никто не вычитает. Три ребёнка, один доиграл (1/3), один умер —
    /// та же степень готовности читается как 1/2.
    #[test]
    fn reaping_a_child_shrinks_the_progress_denominator() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2, 3], 9);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);
        let first = side.tick(&mut world);
        assert_eq!(first.fraction, 1.0 / 3.0, "один из трёх доиграл");

        // Тело 2 (ещё не игравшее) умирает: из списка детей вычеркнуто, знаменатель 3 -> 2.
        world.bodies = vec![1, 3];
        let second = side.tick(&mut world);
        assert_eq!(side.child_order(), &[1, 3], "тело 2 вычеркнуто reep'ом");
        assert_eq!(
            second.fraction, 0.5,
            "1.0 накопителя на двоих — та же готовность, другой знаменатель"
        );
        assert!(!second.done);
    }

    /// A body that leaves the side mid-turn (killed) must not keep the turn from ending, and must
    /// not count toward it either.
    #[test]
    fn a_body_that_leaves_the_side_stops_holding_the_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);
        let first = side.tick(&mut world);
        assert!(!first.done);

        // Body 2 dies: the side is now just the played-out body 1.
        world.bodies = vec![1];
        let second = side.tick(&mut world);
        assert!(second.done);
        assert_eq!(second.fraction, 1.0);
    }

    /// M7.7: a patrolling body with nothing to attack WALKS -- that is its turn. A `fixed` body in
    /// the same position stands still, which is the difference the two behaviours are named for.
    #[test]
    fn a_patrolling_body_walks_when_it_has_nothing_to_attack() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(world.wandered, vec![1]);
        assert!(tick.done, "one patrol leg is the whole turn");

        // The same body without the patrol flag stands still.
        let mut fixed = FakeWorld::armed_and_aimed(&[1], 9);
        fixed.sensed.entry(1).and_modify(|s| s.target = None);
        let mut fixed_side = AiSide::new(2);
        let fixed_tick = fixed_side.tick(&mut fixed);
        assert_eq!(fixed_tick.acted, None);
        assert!(fixed.wandered.is_empty(), "a fixed body does not patrol");
    }

    /// M9: **the patrol point survives across turns.** `thinkPatrol` keeps it in the node
    /// (`+80/+84`) and only draws a new one once the body is standing on it -- which is the whole
    /// difference between a body walking somewhere and a body wandering the map at random, the
    /// symptom the live `r3` run showed.
    #[test]
    fn the_patrol_point_is_drawn_once_and_walked_to_until_the_body_arrives() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        world.next_draw = 42;
        let mut side = AiSide::new(2);

        // Turn one: nothing stored, so the body draws `42` and walks toward it.
        side.tick(&mut world);
        assert_eq!(world.draws, vec![1], "the first turn draws");
        assert_eq!(world.walked_to, vec![(1, 42)]);

        // Turns two and three: still short of `42`, so it must NOT draw again -- it walks to the
        // SAME point. A fresh draw here is exactly the pre-M9 behaviour.
        world.next_draw = 77;
        for _ in 0..2 {
            side.begin_turn();
            side.tick(&mut world);
        }
        assert_eq!(world.draws, vec![1], "a body en route must not draw again");
        assert_eq!(world.walked_to, vec![(1, 42), (1, 42), (1, 42)]);

        // Arrived: standing on the stored point is what makes it draw the next one.
        world.stands_on.insert(1, 42);
        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(world.draws, vec![1, 1], "arriving draws a new point");
        assert_eq!(world.walked_to.last(), Some(&(1, 77)));
    }

    /// M9: an unreachable point is put back rather than ending the patrol for good -- the
    /// original's empty-route case writes the body's own position into `+80/+84`.
    #[test]
    fn an_unreachable_patrol_point_is_cleared_so_the_next_turn_draws_again() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        world.next_draw = 42;
        world.unreachable.insert(42);
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, None, "no walk was queued");
        assert!(tick.done, "the turn still ends");

        // Nothing was stored, so the next turn draws afresh instead of retrying `42` forever.
        world.next_draw = 77;
        world.unreachable.clear();
        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(world.draws, vec![1, 1]);
        assert_eq!(world.walked_to, vec![(1, 77)]);
    }

    /// ⭐ KDR-113: a walk interrupt on a SIGHTING retakes the played-out turn. The patrol leg
    /// marks its body played out the moment the walk is queued; the engine's `OpponentViewDrv`
    /// (`sub_5C0F20` -> code 5) then stops that walk mid-route and the node RETAKES the turn
    /// (`[ДИЗ sub_59CEB0`/`sub_5A00D0`: codes 4/5 -> фаза 1]) -- chooses the target afresh and
    /// fires, all in the same turn. Until the sighting arrived, the side asks the body nothing:
    /// that is the defect the owner's `td.log` turn 14 shows.
    #[test]
    fn a_walk_interrupt_on_a_sighting_retakes_a_played_out_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert!(tick.done, "the leg played the turn out");
        assert!(world.fired.is_empty(), "there was nothing to shoot at");

        // The control: no sighting, the side asks the spent body NOTHING.
        side.tick(&mut world);
        assert!(
            world.wandered.len() + world.fired.len() == 1,
            "a spent body is not asked again: {:?} / {:?}",
            world.wandered,
            world.fired
        );

        // The sighting stops the walk and names the enemy; the SAME turn retakes: the body is
        // unspent, sees its target (the world changed under the walk) and fires.
        world.walk_interrupts.insert(1, 9);
        world.sensed.entry(1).and_modify(|s| s.target = Some(9));
        let retaken = side.tick(&mut world);
        assert_eq!(retaken.acted, Some(Act::Fire { body: 1, target: 9 }));
        assert_eq!(world.fired, vec![(1, 9)]);
        assert!(
            !retaken.done,
            "a retaken turn is not played out -- the side keeps ticking"
        );
        assert!(
            world.walk_interrupts.is_empty(),
            "the sighting was consumed, not kept"
        );
    }

    /// M9: `randomNPC(<n>)` walks -- and it draws through the CIVILIAN draw, carrying its spread,
    /// not through the patrol one. Before M9 these bodies were handed a combat leaf, saw "no
    /// weapon", went to `thinkWeaponSearch` and never came out.
    #[test]
    fn a_random_npc_walks_its_own_square_and_never_enters_the_combat_leaf() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            // A civilian carries no weapon, which is precisely what used to strand it.
            s.has_usable_weapon = false;
            s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
        });
        world.next_draw = 55;
        let mut side = AiSide::new(8);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(
            world.civilian_draws,
            vec![1],
            "it must take its point from its own `CheckPoints` object"
        );
        assert!(
            world.draws.is_empty(),
            "a civilian must not use the patrol pass-field draw"
        );
        assert_eq!(world.walked_to, vec![(1, 55)]);

        // M12 (P1-12): the walk does NOT end the turn. `sub_599020` writes state `5` and returns
        // `0`, so the dispatcher leaves the loop without ever reaching its case `1` -- the one
        // place `*a2 = 1` is written. Until the node landed, this port declared a civilian played
        // out after exactly one action per turn, which no node of the engine does.
        assert!(!tick.done);
        assert_eq!(
            side.node_of(1).map(Node::state),
            Some(NodeState::Civilian(CivilianState::Arrived))
        );

        // Standing on the point: `sub_598A00` queues the turn onto the point's own heading...
        world.stands_on.insert(1, 55);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::CivilianTurn { body: 1 }));
        assert_eq!(world.civilian_turns, vec![(1, 1.0)]);
        assert!(
            !tick.done,
            "...and still returns 0, so the turn is not over"
        );

        // ...and the frame after that runs case `1`, which is what plays the turn out.
        let tick = side.tick(&mut world);
        assert!(tick.done);
        assert_eq!(tick.fraction, 1.0);

        // And it never touched the combat machine: no leaf was left parked in `WeaponSearch`.
        assert_ne!(side.state_of(1), Some(State::WeaponSearch));
    }

    /// M12 (P1-12): the observer, end to end -- a hit parked on the body is handed to the node in
    /// `tick` and the machine runs along the stored vector instead of walking its route.
    ///
    /// This is the wiring the whole task rests on: without it the eleven states are unreachable
    /// past the walking one, because being shot is a civilian's ONLY sense.
    #[test]
    fn a_hit_delivered_through_the_world_sends_the_civilian_running() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.has_usable_weapon = false;
            s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
        });
        world.next_draw = 55;
        world.flee_cell = Some(70);
        world.civilian_hits.insert(
            1,
            CivilianAttacker {
                faction: 4,
                away: [0.0, -1.0, 0.0],
                weapon_nearby: false,
            },
        );
        let mut side = AiSide::new(8);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(
            world.walked_to,
            vec![(1, 70)],
            "it ran to the projected cell, not to its route point 55"
        );
        // M12 wave 2: and "ran" is literal -- `sub_598AB0` calls `sub_545F70(.., 1)` on delivery,
        // which is this port's own `set_gait`. The seam is asked BEFORE the machine ticks.
        assert_eq!(
            world.gaits,
            vec![(1, Gait::Run)],
            "the hit put the body into a run through the world's gait seam"
        );
        // `sub_5993A0` left the node in state `1` and returned `0`, so the body still holds its
        // turn; the frame after is the one that plays it out. (In a live scene that frame comes
        // after the walk has finished, because `previous_action_busy` holds the body off.)
        assert!(side.tick(&mut world).done);

        // ...and the hit was consumed exactly once: the next turn it is back to wandering.
        side.begin_turn();
        world.walked_to.clear();
        side.tick(&mut world);
        assert_eq!(world.walked_to, vec![(1, 55)]);
    }

    /// M9: `indifferent`/`fixednpc` hand the turn straight back -- `sub_59AA50` and `sub_59A9B0`
    /// have no walk in them at all.
    #[test]
    fn an_indifferent_body_ends_its_turn_without_moving_or_drawing() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.has_usable_weapon = false;
            s.civilian = Some(CivilianBehaviour::Still);
        });
        let mut side = AiSide::new(8);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, None, "it does nothing at all");
        assert!(tick.done, "and its turn is over immediately");
        assert!(world.civilian_draws.is_empty());
        assert!(world.walked_to.is_empty());
        // A body reporting a full fraction is what keeps the progress bar honest.
        assert_eq!(tick.fraction, 1.0);
    }

    /// M12: `CivilianNode::tick`'s own preamble gate. Out of combat the eleven-state switch is not
    /// entered at all -- the node reports the turn played out and returns `1.0` without touching a
    /// field -- and the civilian path used to skip past that gate and walk anyway.
    ///
    /// `assert_ne!` on the walk, because "did not act this frame" and "did not walk" are different
    /// answers and only the second is the engine's.
    #[test]
    fn a_civilian_does_not_walk_when_the_combat_gate_is_shut() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.in_combat = false;
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.has_usable_weapon = false;
            s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
        });
        world.next_draw = 55;
        let mut side = AiSide::new(8);

        let tick = side.tick(&mut world);
        assert_ne!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(tick.acted, None);
        assert!(world.civilian_draws.is_empty(), "it must not even draw");
        assert!(world.walked_to.is_empty());
        assert!(tick.done, "\"*a2 = 1\" -- the turn is declared played out");
        assert_eq!(tick.fraction, 1.0, "\"return 1.0\"");
    }

    /// ...and with the gate open the very same body walks, so the test above is pinning the gate
    /// and not some other refusal.
    #[test]
    fn the_same_civilian_walks_once_the_combat_gate_is_open() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.in_combat = true;
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.has_usable_weapon = false;
            s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
        });
        world.next_draw = 55;
        let mut side = AiSide::new(8);

        assert_eq!(side.tick(&mut world).acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(world.civilian_draws, vec![1]);
    }

    /// A patrolling body that SEES somebody attacks instead of patrolling.
    #[test]
    fn a_patrolling_body_with_a_target_attacks_instead() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.patrols = true);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
        assert!(world.wandered.is_empty(), "a target beats a patrol leg");
    }

    /// Nowhere to patrol to: the body simply spends its turn standing, without asking again every
    /// frame.
    #[test]
    fn a_patrolling_body_with_nowhere_to_go_still_ends_its_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        world.refuse_wander.insert(1);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, None);
        assert!(tick.done);
        assert!(!tick.exhausted);
    }

    /// M7.3: a body in SHOCK loses the rest of its turn where it stands, and its tree is left
    /// untouched -- panic replaces the driver in the original, it does not feed the tree.
    #[test]
    fn a_body_in_shock_loses_its_turn_without_thinking() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Frozen);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Frozen { body: 1 }));
        assert!(tick.done);
        assert!(world.fired.is_empty(), "a frozen body must not shoot");
        assert_eq!(side.state_of(1), None, "its leaf must not have been ticked");
    }

    /// A PANICKING body runs from its target instead of firing at it, even with a clear shot.
    #[test]
    fn a_panicking_body_flees_instead_of_firing() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Fleeing);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Flee { body: 1, from: 9 }));
        assert_eq!(world.fled, vec![(1, 9)]);
        assert!(
            world.fired.is_empty(),
            "fleeing must beat a clear line of fire"
        );
    }

    /// Nowhere to run: the body loses the turn rather than being asked every frame forever.
    #[test]
    fn a_cornered_panicking_body_gives_up_its_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Fleeing);
        world.refuse_flee.insert(1);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(tick.done);
    }

    /// BERSERK is not a special case of acting: it fires exactly like a calm body. Pinned so the
    /// arm cannot be quietly folded into the fleeing one.
    #[test]
    fn a_berserk_body_attacks_like_a_calm_one() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Berserk);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
        assert!(world.fled.is_empty(), "berserk is not flight");
    }

    // -----------------------------------------------------------------------
    // M11: an assault body in a running turn
    // -----------------------------------------------------------------------

    /// An `assault` side, armed and looking at a target it cannot shoot.
    fn assault_world(bodies: &[usize], target: usize) -> FakeWorld {
        let mut world = FakeWorld::armed_and_aimed(bodies, target);
        for &body in bodies {
            world.sensed.entry(body).and_modify(|s| s.assault = true);
        }
        world
    }

    /// The difference the whole class exists for, end to end: with the target gone, an assault body
    /// WALKS to where it last saw it; a fixed body on identical inputs does not walk at all.
    #[test]
    fn an_assault_body_chases_the_last_known_position_where_a_fixed_body_does_not() {
        // Turn one takes the target (`thinkFixed` -> state 2 and the rest of the turn spent);
        // turn two is the first one `thinkAttack` itself runs, and that is what writes `+84/+88`.
        let mut world = assault_world(&[1], 9);
        world.stands_on.insert(9, TARGET_HEX);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        assert_eq!(side.assault_state_of(1), Some(AssaultState::Attack));
        side.begin_turn();
        side.tick(&mut world);

        // ...and then the target is gone.
        side.begin_turn();
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.target_hex = None;
            s.aimed_at_target = false;
        });
        let tick = side.tick(&mut world);

        assert_eq!(
            side.assault_state_of(1),
            Some(AssaultState::Pursuit),
            "thinkAttack with no target chases, it does not go home"
        );
        assert_eq!(
            tick.acted,
            Some(Act::Pursue {
                body: 1,
                cell: TARGET_HEX
            })
        );
        assert_eq!(world.walked_to, vec![(1, TARGET_HEX)]);

        // The control: the same scene with the fixed class walks nowhere at all.
        let mut fixed_world = FakeWorld::armed_and_aimed(&[1], 9);
        fixed_world.stands_on.insert(9, TARGET_HEX);
        let mut fixed_side = AiSide::new(2);
        fixed_side.tick(&mut fixed_world);
        fixed_side.begin_turn();
        fixed_world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
        });
        let fixed_tick = fixed_side.tick(&mut fixed_world);
        assert_eq!(fixed_side.state_of(1), Some(State::Return2Base));
        assert_eq!(fixed_tick.acted, None, "a fixed body stands there");
        assert!(fixed_world.walked_to.is_empty());
        assert_ne!(fixed_tick.acted, tick.acted);
    }

    /// Being shot at starts the chase, the chase walks to the SHOOTER's cell, and the flag is
    /// consumed so the same shot cannot restart it next turn.
    #[test]
    fn a_shot_starts_one_chase_and_only_one() {
        let mut world = assault_world(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.shot_at = true;
        });
        world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 77);
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(side.assault_state_of(1), Some(AssaultState::Pursuit));
        assert_eq!(tick.acted, Some(Act::Pursue { body: 1, cell: 77 }));
        assert_eq!(
            world.triggers_taken,
            vec![(1, PursuitTrigger::ShotAt)],
            "the flag is consumed exactly once"
        );
        assert_eq!(world.walked_to, vec![(1, 77)]);

        // The world now reports the flag down, as `take_pursuit_trigger` cleared it; the body keeps
        // walking to the SAME cell instead of asking for another.
        world.sensed.entry(1).and_modify(|s| s.shot_at = false);
        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(
            world.triggers_taken,
            vec![(1, PursuitTrigger::ShotAt)],
            "a consumed flag must not be taken twice"
        );
    }

    /// A report from an ally starts a chase of the reported cell, and it is the OTHER field: the
    /// two triggers must not be collapsed into one.
    #[test]
    fn an_allys_report_starts_a_chase_of_the_reported_cell() {
        let mut world = assault_world(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.enemy_reported = true;
        });
        world
            .pursuit_cells
            .insert((1, PursuitTrigger::Reported), 55);
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Pursue { body: 1, cell: 55 }));
        assert_eq!(world.triggers_taken, vec![(1, PursuitTrigger::Reported)]);
        assert_ne!(world.triggers_taken, vec![(1, PursuitTrigger::ShotAt)]);
    }

    /// `sub_5A44A0`'s state gate, end to end: a body shot at while it is ATTACKING must not
    /// remember it -- the engine refuses the write for states 2, 3 and 4. Held against the same
    /// body in `thinkFixed`, which does remember.
    #[test]
    fn a_body_shot_at_while_attacking_never_remembers_it() {
        let mut attacking = assault_world(&[1], 9);
        attacking.sensed.entry(1).and_modify(|s| s.shot_at = true);
        let mut side = AiSide::new(2);
        side.nodes.insert(1, {
            let mut node = AssaultNode::new();
            node.set_state(AssaultState::Attack);
            Node::Assault(node)
        });
        side.tick(&mut attacking);
        assert_eq!(
            attacking.forgotten,
            vec![1],
            "the flag is dropped, exactly as the engine declines to raise it"
        );
        assert_ne!(side.assault_state_of(1), Some(AssaultState::Pursuit));
        assert!(attacking.triggers_taken.is_empty());

        // The control: the same flag on a body in state 0 does start the chase.
        let mut standing = assault_world(&[1], 9);
        standing.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.shot_at = true;
        });
        standing
            .pursuit_cells
            .insert((1, PursuitTrigger::ShotAt), 12);
        let mut standing_side = AiSide::new(2);
        standing_side.tick(&mut standing);
        assert_eq!(
            standing_side.assault_state_of(1),
            Some(AssaultState::Pursuit)
        );
        assert!(standing.forgotten.is_empty());
    }

    /// "Я увидел врага!" broadcasts -- that is what raises the report on everybody else, and it is
    /// the only writer of the second trigger.
    ///
    /// KDR-131 волна C: радиус — свой у каждого класса (гвардия 34.0, штурмовик 22.0); прежняя
    /// редакция этого теста закрепляла «гвардия не рассылает», что дизасемблер `sub_59D950`
    /// опроверг (`0x697c20` = 34.0 в её собственной ветке «я увидел врага!»).
    #[test]
    fn spotting_an_enemy_tells_the_allies() {
        let mut world = assault_world(&[1], 9);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        assert_eq!(
            world.alerted,
            vec![(1, 9)],
            "thinkFixed follows \"я увидел врага!\" with sub_596A40(..., 22.0)"
        );

        // A FIXED body broadcasts TOO -- `sub_59D950`'s own-sight branch -- but at 34.0
        // (`0x697c20`): гвардия держит дальнюю связь.
        let mut fixed_world = FakeWorld::armed_and_aimed(&[1], 9);
        let mut fixed_side = AiSide::new(2);
        fixed_side.tick(&mut fixed_world);
        assert_eq!(fixed_world.alerted, vec![(1, 9)]);
        assert_eq!(
            fixed_world.alert_ranges,
            vec![crate::logic::ai_node::AI_ALERT_RANGE_FIXED]
        );
        assert_eq!(
            world.alert_ranges,
            vec![crate::logic::ai_node::AI_ALERT_RANGE_ASSAULT]
        );
    }

    /// The chase is one leg per turn, to the same cell, until the body arrives -- and arriving is
    /// what ends it, in `thinkFixed`, on the spot.
    #[test]
    fn a_chase_walks_to_the_same_cell_until_it_arrives_and_then_gives_up_there() {
        let mut world = assault_world(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.shot_at = true;
        });
        world.pursuit_cells.insert((1, PursuitTrigger::ShotAt), 42);
        let mut side = AiSide::new(2);

        side.tick(&mut world);
        world.sensed.entry(1).and_modify(|s| s.shot_at = false);
        for _ in 0..2 {
            side.begin_turn();
            side.tick(&mut world);
        }
        assert_eq!(
            world.walked_to,
            vec![(1, 42), (1, 42), (1, 42)],
            "the same cell every turn -- the memory lives on the node"
        );
        assert_eq!(side.assault_state_of(1), Some(AssaultState::Pursuit));

        // Arrived: "никого не догнал - переход стационарное состояние".
        world.stands_on.insert(1, 42);
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert_eq!(side.assault_state_of(1), Some(AssaultState::Fixed));
        assert_eq!(tick.acted, None, "and it does not walk anywhere else");
        assert_eq!(world.walked_to.len(), 3);
    }

    /// The class a body gets comes from its `ai.txt` row and nothing else: an assault body is never
    /// handed a fixed leaf, and a fixed body never an assault one.
    #[test]
    fn the_two_classes_never_swap_bodies() {
        let mut world = assault_world(&[1], 9);
        world.sensed.entry(2).or_insert(Sensed {
            can_act: true,
            has_usable_weapon: true,
            target: Some(9),
            aimed_at_target: true,
            turned_onto_target: true,
            route_to_target: true,
            at_home: true,
            target_hex: Some(TARGET_HEX),
            ..Default::default()
        });
        world.bodies = vec![1, 2];
        let mut side = AiSide::new(2);
        // F1.2: полный кадр получает только курсорный ребёнок. Тело 1 доигрывает своим
        // кадром, тело 2 получает следующий.
        side.tick(&mut world);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        side.tick(&mut world);
        side.tick(&mut world);

        assert!(side.assault_state_of(1).is_some());
        assert_eq!(side.state_of(1), None, "body 1 must not carry a fixed leaf");
        assert!(side.state_of(2).is_some());
        assert_eq!(
            side.assault_state_of(2),
            None,
            "body 2 must not carry an assault leaf"
        );
    }

    /// Vtable slot 8 (`sub_5A4B90`) and reep (`sub_5969D0`), волна F1.3: тело, покинувшее
    /// сторону (убито, удалено), снимается с ДЕРЕВА ЦЕЛИКОМ — из узлов и из списка детей,
    /// с фиксапом курсора. Прежняя остановка «на месте» (state 6 с сохранением узла) —
    /// порт-решение времён «все дети тикаются», reep движка удаляет ребёнка; узел привязан
    /// к сущности, которой больше нет, поэтому вернувшийся НОМЕР получает свежий лист —
    /// тот же ответ, что у [`Self::forget_body`] (⭐ R4a2b). Юнит-семантика слотов 8/7
    /// ([`Node::stop`]/[`Node::is_stopped`]) остаётся в тестах `ai_node`.
    #[test]
    fn a_body_that_leaves_the_side_is_reaped_from_the_tree() {
        let mut world = assault_world(&[1], 9);
        world.bodies = vec![1, 2];
        world.sensed.insert(
            2,
            Sensed {
                can_act: false,
                has_usable_weapon: true,
                assault: true,
                ..Default::default()
            },
        );
        let mut side = AiSide::new(2);
        // Тело 1 доигрывает своим кадром; тело 2 строит узел и доигрывает своим.
        side.tick(&mut world);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        side.tick(&mut world);
        side.tick(&mut world);
        assert!(side.assault_state_of(2).is_some(), "body 2 has a node");
        assert_eq!(side.child_order(), &[1, 2]);

        // Body 2 dies: `side_bodies` stops listing it; the next frame's service pass reaps
        // it -- узла нет и в списке детей нет, ход сторона не держит.
        world.bodies = vec![1];
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert!(side.node_of(2).is_none(), "reep: узла больше нет");
        assert_eq!(side.child_order(), &[1], "вычеркнут и из списка детей");
        assert!(tick.done, "остановленное/снятое тело не держит ход");

        // ...и вернувшийся НОМЕР — новое тело со свежим листом: ничего из прежней мысли.
        world.bodies = vec![1, 2];
        side.begin_turn();
        side.tick(&mut world);
        side.tick(&mut world);
        assert!(side.node_of(2).is_some(), "свежий узел построен");
        assert_ne!(
            side.assault_state_of(2),
            Some(AssaultState::Stopped),
            "не унаследовал остановку предшественника номера"
        );
        assert_eq!(side.child_order(), &[1, 2], "вернулся в конец списка детей");
    }

    // -- M12 (P1-14): the bots, the bus and the alarmist reach the turn ------------------------
    //
    // These are WIRING tests, not formula tests. Each machine's own arithmetic is covered in its
    // own module (`ai_bot`, `ai_bus`, `ai_civil`); what is checked here is the one thing a unit
    // test of the machine cannot see -- that a placement of that behaviour actually gets that
    // machine, and that the side's turn still ends.

    fn civilian_world(bodies: &[usize], behaviour: CivilianBehaviour) -> FakeWorld {
        let mut world = FakeWorld::armed_and_aimed(bodies, 9);
        for &body in bodies {
            world.sensed.entry(body).and_modify(|s| {
                s.civilian = Some(behaviour);
                s.target = None;
                s.aimed_at_target = false;
                s.route_to_target = false;
            });
            world.stands_on.insert(body, HOME_HEX);
        }
        world
    }

    /// The whole point of P1-14: a placement whose `ai.txt` row is `a_bot` must NOT come out as a
    /// body that stands still. Before this it did, through `CivilianBehaviour::Still`.
    #[test]
    fn an_advertising_bot_gets_a_bot_node_and_walks() {
        let mut world = civilian_world(
            &[1],
            CivilianBehaviour::Bot {
                kind: BotKind::Advertising,
            },
        );
        world.bot_reachable = vec![55];
        let mut side = AiSide::new(8);
        let tick = side.tick(&mut world);
        assert!(
            matches!(side.node_of(1), Some(Node::Bot(_))),
            "the class, not a stand-in"
        );
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(world.walked_to, vec![(1, 55)]);
    }

    /// A `t_bot` must ask its zoned questions and an `a_bot` its unzoned ones -- the one difference
    /// between the two classes that a formula test cannot see, because both live in one machine.
    #[test]
    fn only_a_trading_bot_carries_a_zone_into_the_world() {
        for (kind, zoned) in [
            (BotKind::Advertising, false),
            (BotKind::Trading, true),
            (BotKind::Repair, false),
        ] {
            let mut world = civilian_world(&[1], CivilianBehaviour::Bot { kind });
            world.bot_reachable = vec![55];
            let mut side = AiSide::new(8);
            side.tick(&mut world);
            assert!(!world.bot_zones_asked.is_empty(), "{kind:?} asked nothing");
            assert!(
                world.bot_zones_asked.iter().all(|z| z.is_some() == zoned),
                "{kind:?}: {:?}",
                world.bot_zones_asked
            );
        }
    }

    /// The repair bot reaches its shot through the seam, and the seam's refusal -- which is what
    /// `GameScene` answers -- must not strand it.
    #[test]
    fn a_repair_bot_reaches_the_shot_seam_and_survives_its_refusal() {
        let mut world = civilian_world(
            &[1],
            CivilianBehaviour::Bot {
                kind: BotKind::Repair,
            },
        );
        world.bot_reachable = vec![55];
        let mut side = AiSide::new(8);
        // Turn one: it draws a cell and goes straight into its repair turns.
        assert!(side.tick(&mut world).done);
        assert!(world.repair_shots.is_empty(), "no shot on the drawing turn");
        for turn in 0..3 {
            side.begin_turn();
            assert!(side.tick(&mut world).done, "turn {turn} must end");
        }
        assert_eq!(world.repair_shots, vec![1, 1, 1], "three refused shots");
        assert!(!world.repair_shot_ok, "and `GameScene` refuses them too");
    }

    /// A bus with no route -- which is every bus this port can build -- must still end its turn.
    /// The alternative is a civilian side that never plays out, which is exactly the failure the
    /// unarmed-body trap produced on a live run.
    #[test]
    fn a_bus_with_no_route_still_ends_the_side_turn() {
        let mut world = civilian_world(&[1], CivilianBehaviour::Bus);
        let mut side = AiSide::new(8);
        for turn in 0..5 {
            side.begin_turn();
            let tick = side.tick(&mut world);
            assert!(tick.done, "turn {turn}");
            assert!(!tick.exhausted, "and not by the frame budget");
        }
        assert!(matches!(side.node_of(1), Some(Node::Bus(_))));
        assert!(world.walked_to.is_empty(), "it has nowhere to drive");
    }

    /// The alarmist forces `shock` on ITSELF, every turn, and keeps doing it once shocked.
    ///
    /// The second half is the trap: a shocked body is normally taken out of the machine before its
    /// node is reached, and an alarmist handled that way would panic exactly once.
    #[test]
    fn an_alarmist_forces_shock_on_itself_every_turn_including_while_shocked() {
        let mut world = civilian_world(&[1], CivilianBehaviour::Alarmist);
        let mut side = AiSide::new(8);
        let tick = side.tick(&mut world);
        assert_eq!(world.forced_shocks, vec![1]);
        assert_eq!(tick.acted, Some(Act::Frozen { body: 1 }));
        assert!(tick.done);

        // The world now reports what that write produced.
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Frozen);
        for turn in 1..4 {
            side.begin_turn();
            let tick = side.tick(&mut world);
            assert!(tick.done, "turn {turn}");
            assert_eq!(
                world.forced_shocks.len(),
                turn + 1,
                "turn {turn}: the write must keep happening"
            );
        }
    }

    /// ...and no OTHER civilian class keeps ticking while shocked -- the exemption is the
    /// alarmist's alone, so it cannot quietly become a rule.
    #[test]
    fn a_shocked_wanderer_is_still_taken_out_of_its_machine() {
        let mut world = civilian_world(&[1], CivilianBehaviour::Wanders { spread: 4 });
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Frozen);
        let mut side = AiSide::new(8);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Frozen { body: 1 }));
        assert!(world.civilian_draws.is_empty(), "the node never thought");
    }

    /// `IndifferentNode` (`sub_59AA50`): раз в ход тело отдаётся panic-player'у и кадр
    /// держится, ПОКА реакция играет; затем ход сдаётся. Поиска оружия нет — acted пуст.
    #[test]
    fn an_indifferent_holds_its_turn_only_while_the_panic_reaction_plays() {
        let mut world = civilian_world(&[1], CivilianBehaviour::Indifferent);
        // Реакция играет: выдача (`sub_5AD060`) прозвучала в первом кадре, ход держится.
        // У выданного состояния (шок) есть объект поведения -- иначе singleton тут же чистится.
        world.panic_state = Some(crate::logic::panic::PanicState::Shock);
        let mut side = AiSide::new(8);
        world.panic_playing = true;
        let tick = side.tick(&mut world);
        assert!(!tick.done, "реакция играет -- кадр держится");
        assert_eq!(tick.acted, None, "никакого поиска оружия");
        // Реакция доиграла: тот же ход сдаётся, узел НИЧЕГО не сделал.
        world.panic_playing = false;
        let tick = side.tick(&mut world);
        assert!(tick.done);
        // Новый ход: выдача ПОВТОРЯЕТСЯ (`a2 == nullptr`-вызов сбрасывает фазу)...
        world.panic_playing = true;
        side.begin_turn();
        let tick = side.tick(&mut world);
        assert!(!tick.done, "следующий ход снова ждёт свою реакцию");
    }

    /// KDR-131 волна D, интеграционная: МИРНАЯ СТОРОНА целиком — семь классов фабрики
    /// (`randomNPC`, `a_bot`, `r_bot`, `bus`, `alarmist`, `indifferent`, `fixednpc`) — три
    /// полных хода, каждый доигрывается БЕЗ ПРЕДОХРАНИТЕЛЯ (`exhausted == false`, «this is
    /// a bug» молчит), все тела spent. Indifferent сдает ход через СВОЙ panic-гейт
    /// (`sub_59AA50`), FixedNPC — немедленно (без гейта), т.е. в пр SIDE не просачивается
    /// ни один поиск оружия боевых классов.
    #[test]
    fn a_mixed_peaceful_side_plays_out_whole_turns_without_the_fuse() {
        let behaviours: [(usize, CivilianBehaviour); 7] = [
            (1, CivilianBehaviour::Wanders { spread: 4 }),
            (
                2,
                CivilianBehaviour::Bot {
                    kind: BotKind::Advertising,
                },
            ),
            (
                3,
                CivilianBehaviour::Bot {
                    kind: BotKind::Repair,
                },
            ),
            (4, CivilianBehaviour::Bus),
            (5, CivilianBehaviour::Alarmist),
            (6, CivilianBehaviour::Indifferent),
            (7, CivilianBehaviour::Still),
        ];
        let bodies: Vec<usize> = behaviours.iter().map(|(b, _)| *b).collect();
        let mut world = FakeWorld::armed_and_aimed(&bodies, 9);
        for &(body, behaviour) in &behaviours {
            world.sensed.entry(body).and_modify(|s| {
                s.civilian = Some(behaviour);
                s.target = None;
                s.aimed_at_target = false;
                s.route_to_target = false;
            });
            world.stands_on.insert(body, HOME_HEX);
        }
        world.bot_reachable = vec![55];
        // Мгновенные маршруты фейка списывают ход: как `sub_5AD6D0(.., 7)` в живой сцене.
        world.walk_ends_turn = true;

        let mut side = AiSide::new(8);
        for turn in 1..=3 {
            side.begin_turn();
            // Начало хода: бюджет восстановлен (в живой сцене это refill стороны).
            for &(body, _) in &behaviours {
                world.sensed.entry(body).and_modify(|s| s.can_act = true);
            }
            let mut frames = 0;
            let tick = loop {
                let ticked = side.tick(&mut world);
                if ticked.done {
                    break ticked;
                }
                frames += 1;
                assert!(
                    frames < 500,
                    "turn {turn} never played out; holding={:?}",
                    side.still_holding()
                );
            };
            assert!(!tick.exhausted, "turn {turn}: сработал предохранитель");
            assert_eq!(
                side.spent_count(),
                bodies.len(),
                "turn {turn}: не все тела сыграли"
            );
        }
        // Пройденные кадры: у мирных ходят randomNPC/a_bot, у остальных ход = сам факт тика.
        assert!(
            !world.walked_to.is_empty(),
            "мирная сторона живёт: кто-то ходил"
        );
    }

    /// The panic gate is opened for every peaceful body, and for a `normal` one it costs nothing --
    /// which is the case that runs in this port. A bot whose gate held would never walk.
    #[test]
    fn the_panic_gate_is_free_for_a_calm_bot() {
        let mut world = civilian_world(
            &[1],
            CivilianBehaviour::Bot {
                kind: BotKind::Advertising,
            },
        );
        world.bot_reachable = vec![55];
        let mut side = AiSide::new(8);
        let tick = side.tick(&mut world);
        assert_eq!(
            tick.acted,
            Some(Act::Patrol { body: 1 }),
            "a calm body's gate must not hold it"
        );
        assert!(
            !tick.done,
            "...and a queued walk holds the turn, as it should"
        );
    }

    /// "кончились мувпоинты" -- event `7` -- is what ends a bot's turn, and it must reach the NODE
    /// rather than the caller ending the turn over the node's head. Without it a bot queues a walk
    /// every frame for ever and the frame budget cuts the side off.
    ///
    /// F2.1 (G5): событие приходит КАНАЛОМ мира — как у движка, где узел подписан через
    /// `sub_5AD6D0(this+8, 7)`, а пишет его завершившееся движение. Вывод «can_act == false
    /// ⇒ код 7» снят.
    #[test]
    fn a_bot_out_of_move_points_ends_its_own_turn_through_event_seven() {
        let mut world = civilian_world(
            &[1],
            CivilianBehaviour::Bot {
                kind: BotKind::Advertising,
            },
        );
        world.bot_reachable = vec![55];
        let mut side = AiSide::new(8);
        assert!(!side.tick(&mut world).done, "it walked");
        // Ходьба доиграла на пустом бюджете: мир пишет событие 7.
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        world.move_points_spent.insert(1);
        let tick = side.tick(&mut world);
        assert!(tick.done);
        assert!(!tick.exhausted, "and not by the frame budget");
        assert_eq!(world.walked_to.len(), 1, "one walk, not one a frame");
        assert!(
            !world.move_points_spent.contains(&1),
            "событие погашено доставкой, не осталось висеть"
        );
    }

    /// KDR-131 волна F2.1 (G5), красная проба «хвост vs код 7»: у тела с ПУСТЫМ бюджетом
    /// и НЕ НАЧАТЫМ движением кода 7 нет — ход сдаёт ХВОСТ диспетчера (`sub_5B8160`, mp == 0),
    /// и свитч `thinkAttack` отрабатывает свой настоящий код. Здесь код `1`
    /// («нет линии огня»; у fixedtech подавление не гасит — компаратора у техники нет):
    /// next_target'а нет, тело не сидит → ветка завершения `sub_5B6D30` — сесть и сдать
    /// ход. Прежний синтез «can_act == false ⇒ код 7» эту ветку глушил.
    #[test]
    fn zero_move_points_without_a_started_move_deliver_no_code_seven() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.tech = true; // fixedtech: comparator_for -> None, подавление кода 1 не срабатывает
            s.aimed_at_target = false;
            // Тело смотрит мимо цели: кадр 1 уходит на доворот (не GaveUp) — свитч
            // thinkAttack получит свой кадр следующим проходом.
            s.turned_onto_target = false;
        });
        assert!(world.move_points_spent.is_empty(), "движение не начиналось");
        let mut side = AiSide::new(2);
        // Кадр 1: thinkBase заводит узел в Attack, мир доворачивает; свитч thinkAttack — на
        // следующем проходе, как у движка (ненулевой ответ крутит автомат в том же кадре
        // только у thinkAttack).
        let first = side.tick(&mut world);
        assert_eq!(first.acted, Some(Act::Turn { body: 1, target: 9 }));
        assert!(!first.done);
        // Кадр 2: доворот доиграл, очки кончились БЕЗ движения — события 7 нет, свитч
        // берёт свой настоящий код 1.
        world.sensed.entry(1).and_modify(|s| {
            s.turned_onto_target = true;
            s.can_act = false;
        });
        let tick = side.tick(&mut world);
        assert!(tick.done, "MP == 0: хвост сдал ход");
        assert_eq!(
            tick.acted,
            Some(Act::SitDown { body: 1 }),
            "код 7 не приходил: thinkAttack отработал свой код 1 — присед `sub_5B6D30`"
        );
        assert_eq!(world.sat_down, vec![1]);
    }

    /// ...а завершение движения НА ПОСЛЕДНЕМ очке доставляет код 7 (`5AD6D0(this+8, 7)`):
    /// свежее событие поля `+0x24` сильнее кода 1 — `thinkAttack` берёт ветку `7`
    /// (`phase = 3`, ход сдан на месте), и ветка приседа не запускается.
    #[test]
    fn finishing_a_move_on_the_last_mp_delivers_code_seven() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.tech = true;
            s.aimed_at_target = false;
            s.turned_onto_target = false; // кадр 1 — доворот, как в парном тесте выше
        });
        let mut side = AiSide::new(2);
        side.tick(&mut world); // thinkBase -> Attack, мир доворачивает
                               // Движение только что доиграло на последнем очке — сцена сообщила каналом.
        world.sensed.entry(1).and_modify(|s| {
            s.turned_onto_target = true;
            s.can_act = false;
        });
        world.move_points_spent.insert(1);
        let tick = side.tick(&mut world);
        assert!(tick.done, "код 7: ход сдан на месте");
        assert_eq!(
            tick.acted, None,
            "ветка 7 без приседа — движение, а не игнор-набор, кончило ход"
        );
        assert!(world.sat_down.is_empty());
        assert!(
            !world.move_points_spent.contains(&1),
            "событие погашено доставкой"
        );
    }

    /// `begin_turn` must reset a bot's phase, or `sub_5AD060` runs once in the node's whole life
    /// and the bot's counters never advance past their first turn.
    #[test]
    fn begin_turn_reopens_a_bot_phase() {
        let mut world = civilian_world(
            &[1],
            CivilianBehaviour::Bot {
                kind: BotKind::Advertising,
            },
        );
        world.bot_visible = vec![9];
        let mut side = AiSide::new(8);
        side.tick(&mut world);
        let Some(Node::Bot(node)) = side.node_of(1) else {
            panic!("no bot node");
        };
        assert_ne!(node.phase(), super::super::ai_bot::BotPhase::Fresh);
        side.begin_turn();
        let Some(Node::Bot(node)) = side.node_of(1) else {
            panic!("no bot node");
        };
        assert_eq!(node.phase(), super::super::ai_bot::BotPhase::Fresh);
    }

    /// Every one of the five new behaviours must end the side's turn on its own. This is the check
    /// that would have caught the `thinkWeaponSearch` trap, and it is cheap.
    #[test]
    fn every_new_civilian_class_plays_its_turn_out() {
        let behaviours = [
            CivilianBehaviour::Bot {
                kind: BotKind::Advertising,
            },
            CivilianBehaviour::Bot {
                kind: BotKind::Trading,
            },
            CivilianBehaviour::Bot {
                kind: BotKind::Repair,
            },
            CivilianBehaviour::Bus,
            CivilianBehaviour::Alarmist,
        ];
        for behaviour in behaviours {
            let mut world = civilian_world(&[1, 2], behaviour);
            let mut side = AiSide::new(8);
            let mut done = false;
            for _ in 0..16 {
                let tick = side.tick(&mut world);
                assert!(!tick.exhausted, "{behaviour:?} hit the frame budget");
                if tick.done {
                    done = true;
                    break;
                }
            }
            assert!(done, "{behaviour:?} never played out");
        }
    }

    // -----------------------------------------------------------------------
    // KDR-131 волна A: входы мира
    // -----------------------------------------------------------------------

    /// Волна A2, приёмка спеки: безоружный враг рядом с лежащим оружием идёт в
    /// `thinkWeaponSearch` -> `thinkWeaponTake` (клетка предмета паркуется на узле),
    /// ходит к ней и на прибытии выполняет `sub_5B8460` — после чего уходит домой
    /// (`Return2Base`), а не крутится на месте.
    #[test]
    fn an_unarmed_body_walks_to_the_weapon_site_takes_it_and_heads_home() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.has_usable_weapon = false;
            s.target = None;
            s.aimed_at_target = false;
            s.weapon_site = Some(300);
        });
        world.weapon_sites.insert(1, 300);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        assert_eq!(
            side.state_of(1),
            Some(State::WeaponSearch),
            "клетка предмета запаркована; в WeaponTake узел перейдёт следующим проходом"
        );
        assert_eq!(
            world.walked_to,
            vec![(1, 300)],
            "первый кадр уходит на ходьбу к предмету"
        );
        assert!(
            world.weapons_taken.is_empty(),
            "подбор — только на прибытии"
        );

        // Прибытие: тело стоит на клетке предмета.
        side.begin_turn();
        world.stands_on.insert(1, 300);
        side.tick(&mut world);
        assert_eq!(
            world.weapons_taken,
            vec![(1, 300)],
            "хвост sub_5B8460 выполнен на клетке"
        );
        assert_eq!(
            side.state_of(1),
            Some(State::Return2Base),
            "взял (или предмет пропал) — домой, как у тела sub_59F030"
        );

        // Дом задан — Return2Base уводит тело на спавн-клетку (ходьба тем же ходом).
        side.begin_turn();
        world.spawn_hexes.insert(1, 100);
        world.sensed.entry(1).and_modify(|s| s.at_home = false);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(
            world.walked_to,
            vec![(1, 300), (1, 100)],
            "взял — и ушёл домой, как у тела sub_59F030"
        );
    }

    /// Волна A1: `thinkReturn2Base` ходит ДОМОЙ на спавн-клетку, и по прибытии
    /// (`at_home` из мира) узел снимается в `Base` — состояние живёт, а не
    /// сваливается мгновенно, как при прежней константе `at_home == true`.
    #[test]
    fn a_body_with_a_target_gone_walks_home_to_its_spawn_cell() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        let mut side = AiSide::new(2);
        // Ход 1: цель взята (thinkBase -> Attack).
        side.tick(&mut world);
        assert_eq!(side.state_of(1), Some(State::Attack));

        // Ход 2: мир снял цель, дом известен — thinkAttack отвечает «врагов нет - на
        // базу», и ходьба домой начинается В ТОМ ЖЕ ХОДЕ (обработчик строит маршрут
        // сам, `sub_59E8E0`).
        side.begin_turn();
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.at_home = false;
        });
        world.spawn_hexes.insert(1, 77);
        let tick = side.tick(&mut world);
        assert_eq!(side.state_of(1), Some(State::Return2Base));
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(world.walked_to, vec![(1, 77)], "уходит на спавн-клетку");

        // Ход 3: прибытие — at_home = true из мира -> узел в Base.
        side.begin_turn();
        world.stands_on.insert(1, 77);
        world.sensed.entry(1).and_modify(|s| s.at_home = true);
        side.tick(&mut world);
        assert_eq!(side.state_of(1), Some(State::Base));
    }

    /// Волна A4, приёмка спеки (§5.3): штурмовой ВСТАЁТ на клетку AssaultHex, а не
    /// подходит вплотную: `firing_cell` даёт победителя, он пишется В ПАРУ CHASE-ПОЛЕЙ
    /// (`+72/+76`, `remembered_enemy`), ходьба — к ПОБЕДИТЕЛЮ, не к цели.
    #[test]
    fn an_assault_body_takes_the_firing_cell_into_its_chase_fields_and_walks_there() {
        let mut world = assault_world(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.aimed_at_target = false;
            s.target_in_weapon_range = false;
        });
        world.firing_cells.insert(1, 42);
        let mut side = AiSide::new(2);
        // Ход 1: thinkFixed берёт цель (state 2) и тратит ход; ход 2 — первый проход
        // thinkAttack, в котором `sub_5A5730` выбирает клетку.
        side.tick(&mut world);
        side.begin_turn();
        let tick = side.tick(&mut world);

        assert_eq!(
            world.firing_cells_asked,
            vec![1],
            "sub_5A5730 спрошен ровно один раз за ход"
        );
        assert_eq!(
            side.node_of(1).and_then(|node| match node {
                Node::Assault(node) => Some(node.remembered_enemy()),
                _ => None,
            }),
            Some(Some(42)),
            "победитель записан в chase-поля узла"
        );
        assert_eq!(
            world.walked_to,
            vec![(1, 42)],
            "ходьба к клетке обстрела, НЕ к цели (9)"
        );
        assert_eq!(tick.acted, Some(Act::Reposition { body: 1, target: 9 }));
    }

    /// Волна A4: победитель == своя клетка — ходьбы нет, кадр падает к повороту-выстрелу
    /// тем же проходом («caller падает к триггерам тем же кадром»), клетка в полях.
    #[test]
    fn a_firing_cell_equal_to_the_body_cell_falls_through_to_the_shot() {
        let mut world = assault_world(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.aimed_at_target = true);
        world.firing_cells.insert(1, HOME_HEX);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        side.begin_turn();
        side.tick(&mut world);

        assert_eq!(world.walked_to, vec![], "ходить некуда");
        assert_eq!(world.fired, vec![(1, 9)], "выстрел тем же кадром");
        assert_eq!(
            side.node_of(1).and_then(|node| match node {
                Node::Assault(node) => Some(node.remembered_enemy()),
                _ => None,
            }),
            Some(Some(HOME_HEX)),
            "победитель пишется и когда он совпадает с собственной клеткой"
        );
    }

    /// Волна A4: резерв исчерпан — `firing_cell` отвечает `None`, узел не получает
    /// клетку и кадр падает к выстрелу: прежнее «обычное сближение» штурмовика отменено.
    #[test]
    fn no_firing_cell_means_no_chase_write_and_no_walk() {
        let mut world = assault_world(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.aimed_at_target = true);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(world.firing_cells_asked, vec![1]);
        assert_eq!(
            side.node_of(1).and_then(|node| match node {
                Node::Assault(node) => Some(node.remembered_enemy()),
                _ => None,
            }),
            Some(None),
            "None оригинала не пишет в +72/+76"
        );
        assert_eq!(world.fired, vec![(1, 9)]);
    }

    // -----------------------------------------------------------------------
    // KDR-131 волна B: помощники с побочными эффектами
    // -----------------------------------------------------------------------

    /// Волна B1, приёмка: раненый с аптечкой лечится — `self_heal` спрашивается в верху
    /// `thinkBase` один раз за ход, и ход после этого честно доигрывается.
    #[test]
    fn a_wounded_body_at_base_self_heals_once_per_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
        });
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        assert_eq!(world.healed, vec![1], "thinkBase зовёт sub_5B85B0 в верху");
        assert!(
            side.spent_count() == 1,
            "лечение не держит ход открытым: тело отходившее"
        );

        // Новый ход — новая попытка лечения (каждый ход, как у движка).
        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(world.healed.len(), 2);
    }

    /// Волна B2: мир не отвечает `weapon_site` — безоружное тело по-прежнему доигрывает
    /// ход (прежняя честная дыра «оружия нигде нет», а не зависание в WeaponSearch).
    #[test]
    fn an_unarmed_body_with_no_weapon_site_gives_the_turn_up() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.has_usable_weapon = false;
            s.target = None;
            s.aimed_at_target = false;
        });
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(side.state_of(1), Some(State::WeaponSearch));
        assert!(tick.done, "телу некуда идти — ход окончен");
        assert!(world.walked_to.is_empty() && world.weapons_taken.is_empty());
    }

    // -- KDR-131 волна C: PatrolEnemyNode как ОТДЕЛЬНЫЙ класс ---------------------------------

    /// Приёмка спеки §2.2: патруль ведётся собственной машиной (`Node::Patrol`), а «патрульtech»
    /// остаётся на листе — у техники из трёх состояний нет лечения, сбора и охоты за оружием.
    #[test]
    fn the_patrol_class_gets_its_own_node_and_patroltech_does_not() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.patrols = true;
        });
        world.sensed.entry(2).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.patrols = true;
            s.tech = true;
        });
        let mut side = AiSide::new(2);
        // F1.2: полный кадр получает только курсорный ребёнок, поэтому узел тела 2 строится
        // на ЕГО кадре — втором.
        side.tick(&mut world);
        side.tick(&mut world);
        assert!(
            matches!(side.node_of(1), Some(Node::Patrol(_))),
            "patrol -> PatrolEnemyNode"
        );
        assert!(
            matches!(side.node_of(2), Some(Node::Fixed(_))),
            "patroltech -> the leaf (three states, no weapon hunt)"
        );
    }

    /// Приёмка спеки §2.2 state 5: раненый союзник (<50% HP) с аптечкой в запасе — тело идёт к
    /// нему и лечит (`sub_5B4490(healer, patient)`); повторный вызов не лечит дважды — пациент
    /// снят, узел в thinkPatrol. Здесь же проверка заказа: пациент живёт НА УЗЛЕ (+56).
    #[test]
    fn a_wounded_ally_gets_the_patrol_medic_and_one_cure_only() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.patrols = true;
            s.has_medikit = true;
            s.wounded_ally = Some(7);
        });
        world.cure_ok = true;
        world.distance_answer = Some(5.0);
        let mut side = AiSide::new(2);

        // Далеко: узел в Cure, нога ведёт к клетке пациента.
        world.stands_on.insert(1, 100);
        let first = side.tick(&mut world);
        assert_eq!(
            side.node_of(1).map(|n| n.state()),
            Some(NodeState::Patrol(PatrolState::Cure)),
            "|P|thinkCure"
        );
        assert_eq!(first.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(
            world.walked_to,
            vec![(1, HOME_HEX)],
            "подход — к КЛЕТКЕ пациента (55CAA0 у движка); у фейка это HOME_HEX"
        );

        // В досягаемости: одно лечение, пациент снят, узел вернулся к thinkPatrol.
        world.distance_answer = None;
        let second = side.tick(&mut world);
        assert_eq!(
            second.acted,
            Some(Act::Cure {
                body: 1,
                patient: 7
            })
        );
        assert_eq!(world.cures, vec![(1, 7)]);
        assert_eq!(
            side.node_of(1).map(|n| n.state()),
            Some(NodeState::Patrol(PatrolState::Patrol))
        );

        // Пациент выздоровел (мир больше не называет его раненым): Cure не возвращается.
        world.sensed.entry(1).and_modify(|s| s.wounded_ally = None);
        side.begin_turn();
        side.tick(&mut world);
        assert!(world.cures.len() == 1, "повторного лечения нет");
    }

    /// KDR-131 хвост: событие 3 (смерть, `sub_518BC0` → подписчики Patrol/Assault).
    /// Patrol-половина `sub_59FA50`: пациент `+56` умер — поле снято ДО машины, даже если
    /// мир в том же кадре всё ещё называет его раненым: `thinkCure` не держит Cure и
    /// мёртвого не лечит.
    #[test]
    fn a_dead_patient_is_forgotten_by_the_death_event_even_if_the_world_still_names_him() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.patrols = true;
            s.has_medikit = true;
            s.wounded_ally = Some(7);
        });
        world.cure_ok = true;
        world.distance_answer = Some(5.0);
        world.stands_on.insert(1, 100);
        let mut side = AiSide::new(2);

        // Далеко: узел в Cure, пациент 7 живёт на узле.
        side.tick(&mut world);
        assert_eq!(
            side.node_of(1).map(|n| n.state()),
            Some(NodeState::Patrol(PatrolState::Cure)),
            "|P|thinkCure"
        );

        // Тело 7 выбыло: событие 3 снимает пациента, узел падает в thinkPatrol — хотя
        // `wounded_ally` всё ещё отвечает 7 и аптечка в запасе есть.
        world.gone_bodies.insert(7);
        side.tick(&mut world);
        assert_eq!(
            side.node_of(1).map(|n| n.state()),
            Some(NodeState::Patrol(PatrolState::Patrol)),
            "sub_59FA50: patient +56 cleared by the death event"
        );
        assert!(world.cures.is_empty(), "мёртвого не лечат");
    }

    /// KDR-131 хвост: assault-половина события 3 (`sub_5A4650`) спрашивается у мира в каждом
    /// кадре тика штурмового узла — «репортёр доклада умер? снимай доклад».
    #[test]
    fn the_assault_arm_asks_the_world_to_drop_dead_reporters() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.assault = true);
        let mut side = AiSide::new(2);
        side.tick(&mut world);
        assert_eq!(world.dead_reports, vec![1]);
    }

    /// Приёмка спеки §2.2 state 3: предмет классов 35 на земле — точка сбора переписывается
    /// и тело собирает тройню подбора; после точки сбора — thinkPatrol.
    #[test]
    fn the_patrol_collects_the_rally_point_and_returns_to_patrol() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.patrols = true;
            s.item_site = Some(400);
        });
        world.stands_on.insert(1, 100);
        world.take_things_ok = true;
        world.next_draw = 42;
        let mut side = AiSide::new(2);

        let first = side.tick(&mut world);
        assert_eq!(
            side.node_of(1).map(|n| n.state()),
            Some(NodeState::Patrol(PatrolState::ThingTake)),
            "|P|thinkThingTake"
        );
        assert_eq!(first.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(
            world.walked_to,
            vec![(1, 400)],
            "точка сбора = клетка предмета (+80/+84)"
        );
        assert!(
            world.draws.is_empty(),
            "добыча предмета не переписывает точку патруля жеребьёвкой"
        );

        // На точке: тройня подбора + нормализация, затем thinkPatrol.
        world.stands_on.insert(1, 400);
        let second = side.tick(&mut world);
        assert_eq!(
            second.acted,
            Some(Act::TakeThings {
                body: 1,
                taken: true
            })
        );
        assert_eq!(world.things_taken, vec![(1, 400)]);
        assert_eq!(
            side.node_of(1).map(|n| n.state()),
            Some(NodeState::Patrol(PatrolState::Patrol)),
            "sub_5A2330: LABEL_7 — state = 0"
        );
    }

    /// Приёмка спеки §2.2 state 6: цель скрылась из thinkAttack — не «на базу» (его нет), а
    /// погоня по последней позиции (+80/+84 = +92/+96, state 6).
    #[test]
    fn a_patrol_that_loses_the_target_chases_where_it_last_saw_him() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.patrols = true;
            s.target_in_weapon_range = false;
        });
        world.offer_reposition.insert(1);
        let mut side = AiSide::new(2);

        // Кадр 1: «я увидел врага!» -> thinkAttack (и рассылка 22.0 — thinkPatrol'ова ветка).
        side.tick(&mut world);
        assert_eq!(
            side.node_of(1).map(|n| n.state()),
            Some(NodeState::Patrol(PatrolState::Attack))
        );

        // Кадр 2: цель скрылась — погоня по последней позиции.
        world.sensed.entry(1).and_modify(|s| s.target = None);
        let second = side.tick(&mut world);
        assert_eq!(
            side.node_of(1).map(|n| n.state()),
            Some(NodeState::Patrol(PatrolState::Pursuit))
        );
        assert_eq!(
            second.acted,
            Some(Act::Patrol { body: 1 }),
            "нога погони — та же ходьба, клетка = последняя виденная"
        );
        assert_eq!(
            world.walked_to.last(),
            Some(&(1, TARGET_HEX)),
            "+92/+96 = клетка цели, туда и идём"
        );
    }

    /// Приёмка спеки §2.2 (слоты стопа vtable `0x6960B8`): `sub_59FAC0` пишет СЕМЁРКУ, и
    /// `sub_59FB00` отвечает «остановлен» только у пустой активности.
    #[test]
    fn the_patrol_stopped_slot_writes_seven_and_answers_slot_seven() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.patrols = true;
        });
        // Второе тело нужно лишь чтобы кольцо не опустело; даём ему доиграть за кадр.
        world.sensed.entry(2).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
        });
        let mut side = AiSide::new(2);
        // F1.2: узлы строятся на кадрах своих тел.
        side.tick(&mut world);
        side.tick(&mut world);
        assert!(matches!(side.node_of(1), Some(Node::Patrol(_))));

        // Тело покидает сторону: волна F1.3 — reep (`sub_5969D0`) снимает узел с дерева
        // ЦЕЛИКОМ (см. `a_body_that_leaves_the_side_is_reaped_from_the_tree`); юнит-семантика
        // слота 8 (`sub_59FAC0` — СЕМЁРКУ, не шестёрку: у патруля 6 занята thinkPursuit)
        // остаётся в тестах `ai_node`.
        world.bodies.retain(|&b| b != 1);
        let tick = side.tick(&mut world);
        assert!(side.node_of(1).is_none(), "reep: узла нет");
        assert_eq!(side.child_order(), &[2], "и из списка детей");
        assert!(tick.done, "снятое тело не держит ход");
    }

    /// Приёмка спеки §2.1: безоружный гвардеец у подходящего оружия идёт в 4→5 и поднимает
    /// его, затем возвращается на пост (wave A входы живут).
    #[test]
    fn an_unarmed_guard_walks_to_a_dropped_weapon_picks_it_up_and_returns() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.has_usable_weapon = false;
            s.target = None;
            s.aimed_at_target = false;
            s.at_home = false;
            s.weapon_site = Some(400);
        });
        world.stands_on.insert(1, 100);
        world.spawn_hexes.insert(1, HOME_HEX);
        let mut side = AiSide::new(2);

        // 4: WeaponSearch, нога к клетке предмета.
        let first = side.tick(&mut world);
        assert_eq!(side.state_of(1), Some(State::WeaponSearch));
        assert_eq!(first.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(world.walked_to, vec![(1, 400)]);

        // 5: прибытие — полный хвост `sub_5B8460`, затем Return2Base («взял, домой»).
        world.stands_on.insert(1, 400);
        let second = side.tick(&mut world);
        assert_eq!(
            second.acted,
            Some(Act::TakeWeapon {
                body: 1,
                taken: true
            })
        );
        assert_eq!(side.state_of(1), Some(State::Return2Base));

        // Возврат на пост: ходьба к спавну.
        world.walked_to.clear();
        let _third = side.tick(&mut world);
        assert_eq!(world.walked_to, vec![(1, HOME_HEX)], "домой = спавн-клетка");
    }

    // -- KDR-131 волна C: интеграционная приёмка ----------------------------------------------

    /// Приёмка спеки (интеграционная): ПОЛНЫЙ ход смешанной ИИ-стороны — гвардия, патруль,
    /// штурмовик, patroltech, безоружный — доигрывается без предохранителя
    /// («this is a bug» не срабатывает), и каждый класс рапортует узнаваемо.
    #[test]
    fn a_mixed_side_plays_out_its_whole_turn_without_the_fuse() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2, 3, 4, 5], 9);
        world.fire_ends_turn = true;
        // 1 — гвардия: стоит, считает пустые кадры, доигрывает.
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
        });
        // 2 — патруль: ходит (патрульная нога).
        world.sensed.entry(2).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.patrols = true;
        });
        // 3 — штурмовик: видит цель, стреляет.
        world.sensed.entry(3).and_modify(|s| s.assault = true);
        // 4 — patroltech: лист с флагами, ходит.
        world.sensed.entry(4).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.patrols = true;
            s.tech = true;
        });
        // 5 — безоружный: мир молчит об оружии — честно доигрывает.
        world.sensed.entry(5).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.has_usable_weapon = false;
        });
        let mut side = AiSide::new(2);

        // Три хода: штурмовик по прочитанному телу thinkFixed тратит кадр обнаружения на
        // вход в thinkAttack (фаза 3), а стреляет со следующего хода — как в оригинале.
        for _ in 0..3 {
            side.begin_turn();
            let mut frames = 0;
            loop {
                let tick = side.tick(&mut world);
                frames += 1;
                assert!(
                    !tick.exhausted,
                    "предохранитель сработал на кадре {frames}: это баг, а не правило"
                );
                assert!(frames < MAX_FRAMES_PER_TURN, "ход не кончается сам по себе");
                if tick.done {
                    break;
                }
            }
        }
        assert_eq!(side.spent_count(), 5, "все тела сыграли");
        assert!(
            !world.walked_to.is_empty(),
            "патруль и patroltech сходили с места"
        );
        assert!(
            world.fired.iter().any(|&(body, _)| body == 3),
            "штурмовик выстрелил"
        );
    }

    // -- KDR-131 волна C: техника --------------------------------------------------------------

    /// Приёмка спеки §2.4: FixedTech state 2 — `sub_5A8910`, возврат НАПРАВЛЕНИЯ: после боя
    /// машина доворачивается на КУРС расстановки (`sub_5AE170(.., 0x87)`), а не идёт на
    /// клетку. Прежняя проводка (at_home=true) сваливала Return2Base в Base мгновенно.
    #[test]
    fn a_fixedtech_returns_to_its_original_heading_not_to_a_cell() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.tech = true;
            s.at_spawn_heading = false;
        });
        world.spawn_facings.insert(1, 1.0);
        let mut side = AiSide::new(2);

        // Ход 1: цель есть -> Attack (техника стоит, компаратора у неё нет).
        side.tick(&mut world);
        // Ход 2: цель ушла -> thinkAttack отвечает «врагов нет» -> Return2Base = направление.
        world.sensed.entry(1).and_modify(|s| s.target = None);
        side.begin_turn();
        let second = side.tick(&mut world);
        assert_eq!(side.state_of(1), Some(State::Return2Base));
        assert_eq!(
            second.acted,
            Some(Act::ReturnHeading { body: 1 }),
            "разворот НАПРАВЛЕНИЯ, а не шаг к клетке"
        );
        assert_eq!(world.heading_turns, vec![(1, 1.0)]);
        assert!(world.wandered.is_empty(), "техника не ходит");

        // Фейк повернул тело (`at_spawn_heading = true`): следующий проход — Base.
        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(side.state_of(1), Some(State::Base));
    }

    /// Приёмка спеки §2.6 state 0: AssaultTech в ожидании НЕ делает патрульный шаг
    /// без цели или сигнала (отличие от PatrolTech), и не охотится за оружием.
    #[test]
    fn an_assaulttech_standby_never_patrol_steps() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        // В сцене `assaulttech` читается `assault: true` (свой класс), а НЕ `patrols: true`
        // (та — у Patrol/PatrolTech): очередь «if assault { AssaultNode }» в тике решает.
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.assault = true;
            s.tech = true;
        });
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_ne!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert!(
            world.wandered.is_empty(),
            "никакого патрульного шага без цели"
        );
        assert!(
            world.weapon_site_asked.is_empty(),
            "у техники оружейных состояний нет"
        );
        assert_eq!(
            side.assault_state_of(1),
            Some(AssaultState::Fixed),
            "thinkFixed стоит на месте (после двух пустых проходов — sweep, не шаг)"
        );
    }

    /// Приёмка спеки §2.5: PatrolTech патрулирует (точка всегда проходимая) и в атаке
    /// выбирает клетку WalkingTech-компаратором.
    #[test]
    fn a_patroltech_walks_its_patrol_and_picks_cells_like_a_walker() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.patrols = true;
            s.tech = true;
        });
        world.next_draw = 42;
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(world.walked_to, vec![(1, 42)]);

        // В бою — WalkingTech (`sub_5B31C0`).
        world.sensed.entry(1).and_modify(|s| {
            s.target = Some(9);
            s.target_in_weapon_range = false;
        });
        world.offer_reposition.insert(1);
        side.begin_turn();
        let second = side.tick(&mut world);
        assert_eq!(second.acted, Some(Act::Reposition { body: 1, target: 9 }));
        assert_eq!(world.reposition_kinds, vec![HexComparatorKind::WalkingTech]);
    }
}
