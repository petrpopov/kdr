//! Общие входы и результат тика узлов ИИ (`Inputs`, `Ticked`).

use super::*;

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
    /// Аудит §2.1: `sub_5B60F0`
    /// проверяет ЧЕЛОВЕК ЛИ И СИДИТ ЛИ (`GraphHuman+48 == 1`, у порта
    /// [`super::movepoints::Stance::Crouch`]), а НЕ запас MP. Потребитель один —
    /// [`LeafNode::tick_attack`] после исчерпания ignore-набора: сидит → встать и повторить
    /// попытку, не сидит → ветка завершения. У техники («это не человек») ответ всегда `false`.
    pub is_sitting: bool,
    pub has_usable_weapon: bool,
    pub target_found: bool,
    /// The NEXT visible target after the current one, with the node's ignore list already
    /// subtracted -- `thinkAttack`'s `sub_5B7F10(visible, ignore, &rest)` difference set. `thinkAttack`'s
    /// interrupt-`1` branch consumes it: the current target goes into the list and this one becomes
    /// the focus on the following pass.
    pub next_target: Option<usize>,
    /// A shot was fired AT this body or within `5.0` units of it this turn --
    /// `FixedEnemyNode`'s event-`6` handler (`sub_59CDC0`, the secondary base's only body): not my
    /// own shot and (closer than 5.0 or I am the target) writes `2` into the idle counter `+56`, so
    /// the very next `thinkBase` sweeps instead of idling. THE ASSAULT CLASS DOES NOT DO THIS: its
    /// secondary base slot is `sub_5A4650`, which raises the shot-at flag instead (see
    /// [`Inputs::shot_at`]).
    pub shot_fired_nearby: bool,
    /// The cell of an item worth walking to -- `thinkBase`'s `sub_5B8840(this+64)` arm,
    /// which parks the node in state `7` (`State::KitTake`). `None` in this port unless a world
    /// answers it: no scene feeds item cells to the tree yet.
    pub kit_site: Option<usize>,
    pub remembered_enemy_position: bool,
    pub aimed_at_target: bool,
    /// The node's interrupt field (`+0x24`), now carrying the original's own CODES rather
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
    /// «граната в запасе» (`sub_5B7900`-вопрос БЕЗ переключения). Вторая
    /// половина гейта вооружённости `PatrolEnemyNode` (`thinkPatrol`/`thinkAttack`, оба раза
    /// `sub_5B7900(me) == 0 && sub_5B77E0(me, &PatrolWeaponComparator) == 0`): тело с одними
    /// гранатами вооружено и охотиться за стволом не идёт.
    pub has_grenade: bool,
    /// Живая аптечка в запасе — `sub_5B5B70`-вопрос в чистом виде (у движка
    /// попутно удаляет пустышки; удаление у порта делает лечение — [`AiWorld::cure_ally`]).
    /// Читают ветки «нужно лечить» `thinkPatrol`/`thinkThingTake` и снятие пациента `thinkCure`.
    pub has_medikit: bool,
    /// Раненый союзник (`sub_5B5100 < 50.0`), БЛИЖАЙШИЙ, не сам проситель.
    /// Порт-решение: писателя поля `+56` узла (кто именно паркует пациента) в корпусе не
    /// прочитано — ветка «нужно лечить» `thinkPatrol` известна по строке и переходу, поэтому
    /// мир отвечает кандидатом, а узел хранит его как пациента.
    pub wounded_ally: Option<usize>,
    /// Клетка ближайшего лежащего предмета классов 35 (ствол|патроны|аптечка)
    /// — `sub_5B57C0(me, &cell, 35)`, ветка «увидел на уровне оружие, патроны или аптечку»
    /// `thinkPatrol`'a: на неё переписывается точка `+80/+84`, и узел уходит в `thinkThingTake`.
    pub item_site: Option<usize>,
    /// Пациент в досягаемости лечения — планарная дистанция
    /// `sub_5B59FAD0 <= 1.5`. Заполняется из узла (чей пациент) и мира (сколько до него);
    /// `false` — идти (`55CAA0`-подход у движка, ходьба к клетке пациента у порта).
    pub patient_in_reach: bool,
    /// Тело смотрит на СВОЙ исходный курс (порог `dword_7088D0` = 6°,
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
