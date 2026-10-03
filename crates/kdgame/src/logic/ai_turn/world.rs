//! Трейт `AiWorld`: всё, что сторона ИИ спрашивает у мира и заказывает ему.

use super::*;

/// The scene, as the AI needs it. Implemented by `level::scene::GameScene`; the tests here
/// implement it on a table of numbers, which is the whole reason it is a trait.
pub trait AiWorld {
    /// `sub_5C3800`'s gate: out of combat a leaf does not think at all.
    fn in_combat(&self) -> bool;
    /// Every body of this side that is still alive, in a stable order.
    fn side_bodies(&self, side_code: i32) -> Vec<usize>;
    /// One body's world questions.
    fn sense(&self, body: usize) -> Sensed;
    /// Every enemy this body can see RIGHT NOW -- `thinkAttack`'s visible set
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
    /// Can this body fire at that target right now -- the per-target half of
    /// [`Sensed::aimed_at_target`], asked again when the node's focus moves off the target
    /// `sense` was built around. Default `false` (the conservative end: the node will not fire).
    fn aimed_at(&self, _body: usize, _target: usize) -> bool {
        false
    }
    /// Is this body turned onto that target -- the per-target half of
    /// [`Sensed::turned_onto_target`]. Default `true` so a world that does not answer never holds
    /// a turn open on the angle.
    fn turned_onto(&self, _body: usize, _target: usize) -> bool {
        true
    }
    /// Fire at the target. `false` when the shot did not happen (rejected outright).
    fn fire(&mut self, body: usize, target: usize) -> bool;

    /// Гранатная ветка `thinkAttack` штурмовика (`5A5B10:375-381`). Шов меняет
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
    /// Start walking AWAY from `from`. `false` when there is nowhere to run.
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
    /// Охота state `9` мирного — первый достижимый лежащий ствол В РУКИ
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
    /// recorded when it bumped into it ([`crate::logic::path::PassField`]'s own blocker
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

    /// `sub_5AD060`'s own first half -- evaluate the body's panic selector (morale
    /// against `panic.txt`, the `+36` flag consumed first) and return the state the singleton
    /// parks. Called ONLY at a node's turn start, by [`AiSide::panic_gate`] with `assign`.
    ///
    /// `None` is "no such body / no panic table" and reads as `Normal`, which keeps every test
    /// world that does not model panic on its old behaviour.
    fn refresh_panic(&mut self, _body: usize) -> Option<crate::logic::panic::PanicState> {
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

    /// The cell of an item this body's node wants (`thinkBase`'s `sub_5B8840(this+64)`
    /// arm). `None` until a world feeds item cells to the tree -- the same honesty as
    /// [`AiWorld::civilian_weapon_nearby`].
    fn kit_site(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// `sub_5B64B0` -- "мы подошли к аптечке - возьмем, если сможем". `false` when the
    /// pickup did not happen; either way the node moves on to `Return2Base`, as the helper does.
    fn take_kit(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// `sub_5B85B0` — самолечение раненого узла активной аптечкой
    /// (`sub_5B5100` ранен? → `sub_5B5B70` запас? → `sub_5B79E0` аптечку в руки →
    /// `sub_5B4490(healer, healer)`). НЕ таймер регенерации (`A[19]`, `sub_530710`).
    /// Движок зовёт его в самом верху `thinkBase`/`thinkPatrol`/`thinkWeaponSearch`;
    /// здесь — те же места, действие кадра не занимает (лечение мгновенно).
    fn self_heal(&mut self, _body: usize) -> bool {
        false
    }
    /// спавн-клетка тела — `thinkReturn2Base`'s home (`+44/+48` узла,
    /// записанный конструктором класса из клетки старта; у порта это
    /// `PopulationPlacement::spawn_hex`). `None` = «дома нет», и состояние честно отвечает
    /// «доигран» вместо вечной ходьбы в никуда.
    fn spawn_hex(&self, _body: usize) -> Option<usize> {
        None
    }
    /// `sub_5B59A0(body, &cell)` — «предмет рядом»: клетка ближайшего
    /// лежащего на земле предмета классов 1|2|4 (оружие/патроны/граната), БЕЗ ограничения
    /// радиуса — тело идёт к нему, пока хватает очков хода. Питает `weapon_site_known`
    /// состояний `WeaponSearch`/`WeaponTake`; `None` — мир ничего не отвечает, и безоружное
    /// тело доигрывает ход там, где стоит (прежнее поведение).
    fn weapon_site(&mut self, _body: usize) -> Option<usize> {
        None
    }
    /// `sub_5B8460(&cell, &comparator)` — хвост `thinkWeaponTake` НА КЛЕТКЕ:
    /// подбор в радиусе 1.5 (`sub_5B6320`), граната/экипировка компаратором (`sub_5B7900`/
    /// `sub_5B77E0`), догоняющий подбор с земли (`sub_5B67D0`) и нормализация ≤2 стволов
    /// (`sub_5B4510`). `false` — тело ещё не на клетке; `true` — прибытие состоялось, узел
    /// уходит к `Return2Base` (у штурмового класса — в `thinkFixed`) независимо от того,
    /// нашлось ли само оружие: тело функции всегда пишет `*(this+12) = 2` и отвечает 1.
    fn take_weapon_at(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// `sub_5A5730`'s центр — выбрать клетку обстрела: резерв очков хода
    /// под выстрел/полный поворот (лестница режимов `sub_5B55B0` {0→2→1},
    /// [`crate::logic::ai_node::walk_candidate_radius`]), диск вокруг СЕБЯ этим радиусом
    /// (`sub_5B47D0`), достижимые (`sub_5B54F0`), лучший компаратором AssaultHex/
    /// PatrolHex/... (`sub_5B48A0`). Возвращает ПОБЕДИТЕЛЯ — узел сам пишет его в пару
    /// chase-полей `+72/+76`; `None` — резерв исчерпан или диск пуст («0» оригинала).
    /// Ходьба к победителю — вызывающий (`AiSide::attack_chain`), тем же `sub_5B81B0(0x3A7)`.
    fn firing_cell(&mut self, _body: usize, _target: usize) -> Option<usize> {
        None
    }
    /// Turn `body` on the spot to face `target` -- the `RotateActivity` `thinkAttack` queues
    /// in place of a shot when the angle test fails. `false` when no turn can be started.
    fn turn_toward(&mut self, body: usize, target: usize) -> bool;
    /// Turn `body` through one LEG of the look-round sweep -- the `RotateActivity`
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

    /// хвост: событие 3 шины группового менеджера (`sub_52B9D0`) —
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
    /// хвост: см. [`Self::body_gone`] — assault-половина события 3 (`5A4650`):
    /// репортёр `+48` умер → его доклад снят (`+48 = 0`, заодно и его клетка).
    fn forget_dead_report(&mut self, _body: usize) {}

    /// Take ONE walk-interrupt sighting of `body`'s -- the engine's `OpponentViewDrv`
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

    /// Хвост `sub_5A2330` НА ТОЧКЕ СБОРА — тройня подбора в радиусе 1.5
    /// (патроны `sub_5B6320`, аптечки `sub_5B64B0`, ствол/граната `sub_5B6640`, каждый с
    /// ценой MP) и нормализация ≤2 стволов (`sub_5B4510`, лишние на землю). `false` —
    /// ничего не подобралось; узел в любом случае уходит в `thinkPatrol`.
    fn take_things_at(&mut self, _body: usize, _cell: usize) -> bool {
        false
    }
    /// `sub_5B4490(healer, patient)` в полном обрамлении `sub_5A0BB0`'s
    /// ≤1.5-ветки: `sub_5B79E0` (аптечку в руки), лечение, `sub_5B7900`/`sub_5B77E0`
    /// (вернуться к оружию). `false` — лечение не состоялось.
    fn cure_ally(&mut self, _body: usize, _patient: usize) -> bool {
        false
    }
    /// Планарная дистанция между телами — `sub_5B59FAD0`, вопрос
    /// «пациент в досягаемости 1.5?». `None` читается «в досягаемости»: мир, который не
    /// отвечает, завершает машину вместо вечной ходьбы к пациенту.
    fn bodies_distance(&self, _a: usize, _b: usize) -> Option<f32> {
        None
    }
    /// Курс расстановки тела (`sub_5A8910`'s `+40`, у порта —
    /// [`crate::level::PopulationPlacement::spawn_facing_degrees`]), в радианах.
    /// `None` — «домашнего курса нет»: узел честно доигрывает ход.
    fn spawn_facing(&self, _body: usize) -> Option<f32> {
        None
    }
    /// `sub_5AE170(entity, heading, 0x87)` — доворот на заданный курс
    /// (маска AIM `0x87`, биллинг по `sub_527830`). `false` — поворот не состоялся.
    fn turn_to_heading(&mut self, _body: usize, _heading: f32) -> bool {
        false
    }
    /// «встать» — `sub_5B6D80`, да-ветка `sub_5B60F0` в `Fixed::thinkAttack` после
    /// исчерпания ignore-набора (аудит §2.1). Тело должно сменить стойку на стоячую
    /// (`GraphHuman+48` из `1` наружу); `false` — мир не смог (нет тела/таблиц, отказ цены),
    /// и кадр тогда рапортует [`Act::GaveUp`], а не крутится на месте.
    ///
    /// Defaulted to `false`: мир, который не умеет менять стойку, честно отказывает, и сидячее
    /// тело доигрывает ход там, где стоит.
    fn stand_up(&mut self, _body: usize) -> bool {
        false
    }

    /// хвост: «сесть» — `sub_5B6D30`, гейт-обёртка над `sub_545FC0(…, 1)`:
    /// действие только если тело ещё НЕ сидит (`GraphHuman+48 != 1`), иначе no-op без цены.
    /// Два места вызова у движка, оба в `Fixed::thinkAttack` (`sub_59CEB0`): сесть перед
    /// выстрелом (после пройденной проверки угла, перед `sub_5B6CA0`) и в не-да ветке
    /// `sub_5B60F0` («игнор-набор исчерпан, не сидит») — там же `phase = 3`. Отказ мира
    /// (`527F40`: MP меньше цены смены стойки) выстрелу НЕ мешает — возвращаемое значение
    /// у движка игнорируется, так и здесь.
    fn sit_down(&mut self, _body: usize) -> bool {
        false
    }

    /// хвост: осанка штурмовика по ЗДОРОВЬЮ — `sub_5A5B10`, `[ДИЗ 0x5A627F]`:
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
