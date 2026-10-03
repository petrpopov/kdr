//! Общие типы хода стороны ИИ: настроение, ощущения, поведение гражданского, действие.

use super::*;

/// What PANIC has done to a body, in the terms the AI turn acts on.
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
    /// Аудит §2.1: `sub_5B60F0` — ЧЕЛОВЕК ЛИ И СИДИТ ЛИ (`GraphHuman+48 == 1`, у
    /// порта [`super::movepoints::Stance::Crouch`]), НЕ запас MP. Техника («это не человек»)
    /// отвечает `false` всегда. Потребитель — `FixedEnemyNode::tick_attack` после исчерпания
    /// ignore-набора: сидит → встать (`sub_5B6D80`, [`Act::StandUp`]) и повторить попытку;
    /// не сидит → ветка завершения.
    pub is_sitting: bool,
    pub has_usable_weapon: bool,
    /// The body this one would attack, by the caller's own body index.
    pub target: Option<usize>,
    /// The NEXT visible target with this node's ignore list subtracted --
    /// `thinkAttack`'s difference set (`sub_5B7F10`). Filled by [`AiSide::tick`] from
    /// [`AiWorld::visible_targets`]; a `Some` here is what makes interrupt `1`
    /// ("нет линии огня") a RETARGET instead of a give-up.
    pub next_target: Option<usize>,
    /// A shot landed on this body or within `5.0` of it this turn -- the event-`6`
    /// handler `sub_59CDC0`, which writes `2` into the idle counter and makes the next
    /// `thinkBase` sweep at once. See [`crate::logic::ai_node::Inputs::shot_fired_nearby`].
    pub shot_fired_nearby: bool,
    /// The item cell `thinkMedkitTake` walks to -- `thinkBase`'s `sub_5B8840(this+64)`
    /// arm. See [`crate::logic::ai_node::Inputs::kit_site`].
    pub kit_site: Option<usize>,
    /// Клетка ближайшего лежащего на земле оружия/патронов/гранаты —
    /// `sub_5B59A0(body, &cell)` «предмет рядом» (`thinkWeaponSearch`'s own question, маска
    /// классов 1|2|4, запрос БЕЗ ограничения радиуса — ближайший по планарной дистанции).
    /// `None`, пока мир не отвечает; потребитель — парковка клетки на узле перед состояниями
    /// `WeaponSearch`/`WeaponTake` (у движка тот же слот `+64/+68`, что и у аптечки).
    pub weapon_site: Option<usize>,
    /// The target can be fired at right now -- line of fire clear and the shot affordable.
    pub aimed_at_target: bool,
    /// The body is TURNED onto its target closely enough to shoot -- the engine's own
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
    /// What panic has made of this body -- see [`Mood`].
    pub mood: Mood,
    /// This body patrols when it has nothing to attack -- its `ai.txt` row says `patrol` or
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
    /// хвост: `ai.txt`-тип `assaulttech` — тот же класс узла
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
    /// `AssaultHexComparator`'s K2/K3, so what is
    /// carried here is the RANGE test alone -- `range >= dist(me, him)`, with `range` the very
    /// number the comparators gate on ([`crate::logic::ai_node::HexComparator::effective_range`]).
    ///
    /// Getting this wrong is not theoretical: standing in `aimed_at_target` for it (line of fire
    /// plus affordability) sent every armed guard on `h_house` walking eleven hexes at the player
    /// instead of shooting him, and the full test suite caught it where the unit tests could not.
    pub target_in_weapon_range: bool,
    /// (N3): **«моя команда засекла врага»** — `sub_5B4AC0` (the GROUP's visible-enemy
    /// set) answered non-empty for this body's subteam. Asked only when the body's own vision
    /// found nothing (`thinkBase`'s branch order), and its answer then FEEDS the target:
    /// [`Self::target`] carries the group's report and [`Self::group_spotted_enemy`] says whose
    /// report it was -- the split `FixedEnemyNode::thinkBase` itself builds its comparator
    /// branch on (own set -> `Assault`, group set -> `Fixed`).
    pub group_spotted_enemy: bool,
    /// Граната в запасе (`sub_5B7900`-вопрос без переключения) — вторая
    /// половина гейта вооружённости патруля. Техника и остальные классы не читают.
    pub has_grenade: bool,
    /// Живая аптечка в запасе (`sub_5B5B70`, чистый запрос) — читают
    /// «нужно лечить» и снятие пациента `thinkCure`.
    pub has_medikit: bool,
    /// Ближайший раненый союзник (`sub_5B5100 < 50.0`, не сам проситель).
    /// Писателя поля-пациента `+56` в корпусе не прочитано — мир отвечает кандидатом
    /// ([`Inputs::wounded_ally`]).
    pub wounded_ally: Option<usize>,
    /// Клетка ближайшего лежащего предмета классов 35
    /// (`sub_5B57C0(me, &cell, 35)`) — вход в `thinkThingTake`.
    pub item_site: Option<usize>,
    /// Тело снова смотрит на курс расстановки (разница < 6°,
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
    /// `IndifferentNode` (`sub_59AA50`) — паника-подготовка/ожидание/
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
    /// A panicking body running away from what it can see.
    Flee {
        body: usize,
        from: usize,
    },
    /// A body in shock, which loses the rest of its turn where it stands.
    Frozen {
        body: usize,
    },
    /// A body turning on the spot to face its target before it can shoot.
    Turn {
        body: usize,
        target: usize,
    },
    /// A body with no line of fire to its current target put that target into the node's
    /// ignore list and re-focused on the next visible one -- `thinkAttack`'s interrupt-`1` branch
    /// ("нет линии огня - добавляем врага в список игнорирования"). Its own report and NOT
    /// [`Act::GaveUp`], because the node stays in [`State::Attack`] and fires on a later frame.
    Retarget {
        body: usize,
        ignored: usize,
    },
    /// `thinkMedkitTake`'s arrival line -- "мы подошли к аптечке - возьмем, если сможем"
    /// (`sub_5B64B0`). The node moves on to `Return2Base` either way; the report says whether the
    /// pickup happened.
    TakeKit {
        body: usize,
        taken: bool,
    },
    /// «встать» — `sub_5B6D80`, да-ветка `sub_5B60F0` в `Fixed::thinkAttack` после
    /// исчерпания ignore-набора (аудит §2.1: тот предикат — «человек и сидит», не MP). Узел при
    /// этом уже очистил ignore и держит `phase = 2`: встав, кадр спустя тело перерешает с полным
    /// набором — у стоящего линия огня может открыться.
    StandUp {
        body: usize,
    },
    /// Хвост (B6): «сесть» — `sub_5B6D30`, не-да ветка `sub_5B60F0` в
    /// `Fixed::thinkAttack`: игнор-набор исчерпан, боец не сидит — сесть и сдать ход
    /// (`phase = 3`). Узел при этом уже поставил `phase = TurnPhase::Spent`; мир отказал
    /// по MP или нет — ход всё равно сдан, отчёт только фиксирует попытку.
    SitDown {
        body: usize,
    },
    /// A body turning through one leg of its look-round sweep.
    Sweep {
        body: usize,
        leg: u32,
    },
    /// A patrolling body walking to a point near itself, having nothing to attack.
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
    /// Тело добралось до клетки предмета и выполнило хвост `sub_5B8460`
    /// (подбор в радиусе 1.5, граната/экипировка компаратором, нормализация ≤2). `taken`
    /// говорит, удалось ли что-то подобрать; узел в любом случае уходит из `WeaponTake`
    /// (фиксированный лист — к `Return2Base`, штурмовой — в `thinkFixed`).
    TakeWeapon {
        body: usize,
        taken: bool,
    },
    /// Хвост `thinkThingTake` на точке сбора — тройня подбора
    /// (`sub_5B6320`/`sub_5B64B0`/`sub_5B6640`) и нормализация ≤2 стволов (`sub_5B4510`);
    /// `taken` — подобралось ли что-нибудь. Узел в любом случае уходит в `thinkPatrol`.
    TakeThings {
        body: usize,
        taken: bool,
    },
    /// `sub_5B4490(healer, patient)` — хиллер переключил аптечку и полечил
    /// раненого союзника (`sub_5A0BB0`'s ≤1.5-ветка).
    Cure {
        body: usize,
        patient: usize,
    },
    /// `sub_5AE170(entity, heading, 0x87)` — доворот НАПРАВЛЕНИЯ на исходный
    /// курс (FixedTech `thinkReturn2Base`): машина возвращается к курсу расстановки, а не
    /// к клетке.
    ReturnHeading {
        body: usize,
    },
}
