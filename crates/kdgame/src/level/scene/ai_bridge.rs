//! Мост к ИИ и гражданским: цели, маршруты, патрули, оружие.

use crate::level::scene::*;

impl GameScene {
    /// The enemy this body would shoot at -- the NEAREST hostile body it can currently see.
    ///
    /// ⚠️ **"Nearest" is this port's own rule.** The original picks with `EnemyComparator`
    /// (vtable `0x695B94`) and its `*WeaponComparator` siblings, none of which has been read; what
    /// they weigh (distance, health, threat, cover) is unknown. Distance is the one term that is
    /// certainly among them.
    ///
    /// **(б): вопрос враждебности здесь один — `sub_5767A0`**
    /// ([`Self::hostile_between`], ключ стороны: `4` → литерал `"player"`, `2`/`8` → подкоманда
    /// из контекста). Прежний собственный предикат порта по ДВУМ подкомандам без сторон снят:
    /// у оригинала его нет, и он не видел во взломанном дроне цели — сторона дрона уже `4`
    /// (ключ `"player"`), а подкоманда либо чужая (`"police"`), либо стёрта дверью
    /// (`[ДИЗ 0x528979]`). Именно поэтому полиция целилась в бывшего дрона только через
    /// групповое зрение ([`Self::group_visible_hostiles`]), где предикат уже был правильным.
    #[must_use]
    pub(in crate::level::scene) fn ai_target_for(&self, body: usize) -> Option<usize> {
        let observer = self.try_body(body)?;
        let visible =
            self.visible_bodies_matching(body, |other| self.hostile_between(body, other))?;
        visible.into_iter().min_by(|&a, &b| {
            let distance = |index: usize| {
                self.try_body(index).map_or(f32::MAX, |p| {
                    Vec3::from_array(p.position)
                        .distance_squared(Vec3::from_array(observer.position))
                })
            };
            distance(a)
                .partial_cmp(&distance(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    /// The weapon `body` shoots with, whichever kind of body it is.
    ///
    /// 2026-08-14 ≙ `sub_516A10(storage, 1)`: a person's weapon is their ACTIVE item when that
    /// item is a weapon, **not** whatever is in their hands. `EntityShootManager` (`sub_5AE2E0`)
    /// opens with `0x5AE327 push 1` / `0x5AE332 call 0x516A10` [ДИЗ], and so do the reload
    /// (`sub_566AD0`), the three `Switch2*shot` and the weapon sound. While the quick-access flag is
    /// down `sub_516A10` returns slot 3 itself, so this is the hands for every AI body and for a
    /// player who never pressed `B` — which is why the old reading looked right.
    ///
    /// An active item that is NOT a weapon answers `None` here, and `Self::fire_between` refuses
    /// the shot outright, exactly as the original's early `return` on a null does. That is not an
    /// edge case but the design: `AttackCursorMgr` (`sub_571250`) has a third branch printing
    /// `gf_not_for_attack` for precisely this state.
    ///
    /// A vehicle's weapon is its own
    /// `tech.txt` row ([`crate::logic::people::TechInfo::as_weapon`], whose doc carries the
    /// disassembly showing the engine reads the two through different vtable slots and lets the
    /// vehicle's answer win). The ammunition is `None` for a vehicle, and that is not a gap: the
    /// base damage slot takes its TYPE from the cartridge ([`crate::logic::damage::shot_slots`]),
    /// and a `tech.txt` row authors its own type in the damage cell itself (`41,shock`).
    ///
    /// Every combat path goes through here, so a vehicle either shoots everywhere or nowhere --
    /// which is the property the `r4`/`r5` runs kept breaking on, once per call site.
    ///
    /// An associated function over the two FIELDS it needs rather than a `&self` method, so that a
    /// caller can hold the weapon and still reach `self.rng` -- the borrow checker splits field
    /// borrows but not whole-`self` ones.
    #[must_use]
    pub(in crate::level::scene) fn body_weapon<'a>(
        placement: &'a PopulationPlacement,
        tables: &'a ItemTables,
    ) -> Option<(
        &'a crate::logic::items::WeaponInfo,
        Option<&'a crate::logic::items::AmmoInfo>,
    )> {
        if placement.is_vehicle {
            return placement.tech_weapon.as_ref().map(|weapon| (weapon, None));
        }
        let (slot, _rounds) = Self::active_weapon_slot_of(placement, tables)?;
        let item = placement.inventory.slot(slot)?;
        Some((item.weapon(tables)?, item.ammo(tables)))
    }

    /// M11-fix: `attack::Target::from_rear`, computed instead of hardcoded.
    ///
    /// The predicate itself is `sub_584B90` and lives in [`crate::logic::facing::is_from_rear`],
    /// with the disassembly in its own doc. What this seam adds is the two conversions the shot
    /// site has to get right and nothing else checks:
    /// * the target's facing is stored in DEGREES on [`PopulationPlacement::facing_degrees`] while
    ///   [`crate::logic::facing`] works in radians throughout, and
    /// * the direction handed over must run MUZZLE -> AIM (the way the shot travels, not the way
    ///   back to the shooter) and must be NORMALIZED, because the predicate's `z * z` term is only
    ///   scale-free against a unit vector.
    ///
    /// Until this existed the call site passed a literal `false`, so `armors.txt`'s `rear_amplify`
    /// column never took part in a single shot in the running game.
    #[must_use]
    pub(in crate::level::scene) fn shot_from_rear(
        target_facing_degrees: f32,
        muzzle: Vec3,
        aim: Vec3,
    ) -> bool {
        facing::is_from_rear(
            target_facing_degrees.to_radians(),
            (aim - muzzle).normalize_or_zero(),
        )
    }

    /// Can `body` fire at `target` RIGHT NOW -- an affordable, loaded shot.
    ///
    /// This is [`crate::logic::ai_node::Inputs::aimed_at_target`]. The original's own handler turns
    /// the body onto its target over several frames and only then fires; this port has no recovered
    /// turn-onto-target step for the AI at all, so "aimed" means the factory's own gates would not
    /// refuse the pull.
    ///
    /// **ЛИНИИ ОГНЯ ЗДЕСЬ НЕТ — и обратно ставить нельзя.** Прежняя редакция ходила
    /// лучом «глаза → глаза» через [`shot::line_of_fire`] и отвечала «нет» на геометрию между
    /// телами. У оригинала такой предпроверки ПЕРЕД выстрелом не существует: после доворота на 6°
    /// фабрика `sub_5B71A0` ставит выстрел ВСЕГДА (свои отказы — только «нет оружия/патронов» и
    /// цена хода), а вопрос «дойдёт ли пуля» решается ВНУТРИ полёта пули (`sub_5BA230` →
    /// `sub_5B9540`; у порта — [`Self::fire_one_bullet`]). Дверь здесь была порт-сторонней, и
    /// именно она кормила живой баг «Лорис не стреляет, топчется туда-сюда»: обе клетки
    /// `patrol_prefers` вне дальности → отход, линия через стену комнаты → отказ выстрела,
    /// «подойдём поближе» → снова отход. Линия у порта остаётся только ПОДСКАЗКОЙ выбора позиции
    /// (`sub_5B6130` ≙ [`Self::ai_position_suitable`]) и свойством самой пули.
    #[must_use]
    pub(in crate::level::scene) fn ai_can_fire(&self, body: usize, target: usize) -> bool {
        let (Some(shooter), Some(_victim)) = (self.try_body(body), self.try_body(target)) else {
            return false;
        };
        let Some((weapon, _ammo)) = Self::body_weapon(shooter, &self.item_tables) else {
            return false;
        };
        // M11-fix (audit F4): priced in the mode this body is actually on, so the AI's affordability
        // check and `Self::fire_between`'s own debit can never disagree about what a shot costs.
        let cost = shot::mp_cost(weapon, shooter.fire_mode);
        if cost > shooter.current_mp.unwrap_or(0) {
            return false;
        }
        // M11-fix (audit F4): an empty magazine is `sub_5BA800`'s own first refusal. Without this
        // the AI would keep choosing a shot `Self::fire_between` then declines, and spend its whole
        // turn doing it.
        if !shot::has_rounds(
            Self::active_weapon_slot_of(shooter, &self.item_tables)
                .and_then(|(_slot, rounds)| rounds),
        ) {
            return false;
        }
        // «прицелен» = фабрика пропустит. Тела на линии и геометрия — не часть
        // вопроса (см. доку выше): ими занимается полёт пули.
        true
    }

    /// The reachable hex that gets `body` CLOSEST to `target`, and the route to it.
    ///
    /// Returns `None` when the body is already as close as its own passability field can take it --
    /// which is what "no route" means for [`crate::logic::ai_node::Inputs::route_available`].
    ///
    /// ⚠️ This walks STRAIGHT AT the target, which no comparator ever does. It is now reached by
    /// one path only -- `AssaultEnemyNode`'s interrupt-`1` branch, "подойдем поближе", which really
    /// does route at the enemy (`sub_5A5B10`). Every leaf that chooses WHERE TO STAND goes through
    /// [`Self::ai_reposition_route`] instead.
    #[must_use]
    pub(in crate::level::scene) fn ai_route_toward(
        &self,
        body: usize,
        target: usize,
    ) -> Option<(usize, Vec<usize>)> {
        self.ai_route(body, target, true)
    }

    /// M12: `|F|thinkAttack: выбираем лучшую точку и идем в нее` -- the route a FIXED body walks
    /// when it decides where to shoot from, and the replacement for the invented straight walk at
    /// the target that stood here before.
    ///
    /// The pipeline is the engine's, function for function (`sub_59CEB0`'s `*(this+12) == 1` block;
    /// the disassembly is quoted on [`crate::logic::ai_turn::AiWorld::reposition`]):
    ///
    /// 1. **`sub_5B47D0`** -- the candidate cells, a disc of radius
    ///    [`crate::logic::ai_node::POST_CANDIDATE_RADIUS`] around the body's POST. The engine builds
    ///    that list once, in `sub_59CAC0`, and caches it on the node at `+76`; this rebuilds it per
    ///    call, which is the same set for the same post and saves carrying a cache the node has no
    ///    other use for.
    /// 2. **`sub_55C270`** -- flood the body's pass field, which is
    ///    [`crate::logic::path::PassField`].
    /// 3. **`sub_5B54F0`** -- keep the cells the flood reached (`+12 != -1`).
    /// 4. **`sub_5B30F0` + `sub_5B48A0`** -- build `FixedHexComparator` off the two bodies' world
    ///    points and reduce.
    /// 5. **`sub_5B5370`** -- if the winner is the cell the body already stands on there is no walk
    ///    at all, and the engine falls through to turning and shooting. `None` says exactly that.
    ///
    /// **The POST is [`PopulationPlacement::spawn_hex`], and as of P1-11 that is a READING.** It
    /// used to be flagged here as an inference for want of a writer of the node's `+44/+48`; the
    /// writer is `FixedEnemyNode`'s own constructor, disassembled on
    /// [`crate::logic::ai_node::POST_CANDIDATE_RADIUS`]:
    ///
    /// ```asm
    /// 0x0059c898  mov  eax, [ebx + 0x18]   ; node+24 = the body's entity id
    /// 0x0059c8a4  call 0x5b5370            ; ...which cell it is standing on RIGHT NOW
    /// 0x0059c8ae  lea  esi, [ebx + 0x2c]   ; node+44 <- that cell
    /// 0x0059c8d1  push 0xa                 ; ...and the disc of radius 10 around it
    /// 0x0059c8d4  call 0x5b47d0
    /// ```
    ///
    /// The node is built with the level, so "the cell the body stands on when its node is created"
    /// IS the cell it was placed on. The guess was right; it is no longer a guess.
    ///
    /// M12 (P1-11): `kind` chooses the predicate, and that is the ONLY thing that differs between a
    /// guard holding its post, a patrol drifting off it and a vehicle closing in -- everything
    /// above is shared by all four classes in the engine too. Picked by
    /// [`crate::logic::ai_turn::AiSide::comparator_for`].
    ///
    /// # M12 (P1-17): the WALKING classes centre the disc somewhere else, and size it themselves
    ///
    /// Steps 2-5 are shared by all four classes; step 1 is not, and getting that wrong is what kept
    /// `Patrol`/`WalkingTech` unwired for a milestone. Two shapes, both the engine's:
    ///
    /// | class | centre | radius |
    /// |---|---|---|
    /// | `fixed` (`sub_59CEB0`/`sub_59D950`) | the POST, [`PopulationPlacement::spawn_hex`] | [`crate::logic::ai_node::POST_CANDIDATE_RADIUS`] = `10`, a real immediate |
    /// | `patrol`/`patroltech` (`sub_59FD00`, `sub_5A9000` &co) | the cell the body is standing on, `sub_5B5370` | [`Self::ai_walk_radius`] -- what is LEFT of the move points |
    ///
    /// A walking body whose radius comes out non-positive chooses no cell at all this turn, which is
    /// `sub_59FD00`'s own `0x59FE0D je 0x5A00A9`, reproduced here as an empty candidate list rather
    /// than as a special case.
    #[must_use]
    pub(in crate::level::scene) fn ai_reposition_route(
        &self,
        body: usize,
        target: usize,
        kind: ai_node::HexComparatorKind,
    ) -> Option<Vec<usize>> {
        let sealed = self.sealed_grid.as_ref()?;
        let mover = self.try_body(body)?;
        let victim = self.try_body(target)?;
        let walking = matches!(
            kind,
            ai_node::HexComparatorKind::Patrol | ai_node::HexComparatorKind::WalkingTech
        );
        let (centre, radius) = if walking {
            (mover.hex, self.ai_walk_radius(body))
        } else {
            (mover.spawn_hex, ai_node::POST_CANDIDATE_RADIUS)
        };
        let (post_x, post_y) = sealed.coords(centre)?;
        #[expect(
            clippy::cast_possible_wrap,
            reason = "grid coordinates are file-bounded (57x77 on the largest shipped map)"
        )]
        let raw = ai_node::candidate_disc(
            (post_x as i32, post_y as i32),
            radius,
            sealed.width,
            sealed.height,
        );
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, mover.hex, occupant_lookup(&occupancy));
        let reachable = ai_node::keep_reachable(
            &raw,
            |(x, y)| {
                sealed
                    .index(x, y)
                    .is_some_and(|hex| field.distance(hex).is_some())
            },
            // The engine passes `1` here. What the extra `+52 == 0` test means is unread, so the
            // flag is carried and does nothing -- see `keep_reachable`.
            true,
        );
        let candidates: Vec<usize> = reachable
            .into_iter()
            .filter_map(|(x, y)| sealed.index(x, y))
            .collect();

        let comparator = ai_node::HexComparator::new(
            [mover.position[0], mover.position[1]],
            [victim.position[0], victim.position[1]],
            Self::ai_weapon_range(mover, &self.item_tables),
        )
        .with_armament(
            Self::ai_assault_armament(mover, &self.item_tables, self.unit_inv.as_ref()),
            self.unit_inv.map_or(
                crate::logic::unit_inv::DAMAGE_FALL_OFF_FACTOR_DEFAULT,
                |inv| inv.damage_fall_off_factor,
            ),
        );
        let point = |hex: usize| {
            let centre = sealed.hexes[hex].center;
            [centre[0], centre[1]]
        };
        let best = ai_node::pick_best(&candidates, |candidate, best| {
            comparator.prefers(kind, point(candidate), point(best))
        })?;
        if best == mover.hex {
            return None;
        }
        let path = field.path_to(sealed, best)?;
        if path.is_empty() {
            return None;
        }
        Some(path)
    }

    /// M12: the `v4` every `*HexComparator` computes at the top of its `operator()`, before the
    /// shared `if (v4 > 1) --v4`.
    ///
    /// Two branches, both the engine's and both proved on
    /// [`crate::logic::ai_node::HexComparator::person_range`]:
    ///
    /// * a PERSON sums the `range` column of the weapon in their hands and of the cartridge loaded
    ///   in it -- and scores **zero** with nothing loaded, because the engine's `je` skips the sum;
    /// * a VEHICLE's slot-7 answer overwrites that unconditionally (`sub_516690(sub_5B23E0(...))`),
    ///   and this port already presents a `tech.txt` row through
    ///   [`crate::logic::people::TechInfo::as_weapon`], so its `range` is taken directly.
    #[must_use]
    pub(in crate::level::scene) fn ai_weapon_range(
        placement: &PopulationPlacement,
        tables: &ItemTables,
    ) -> i32 {
        let Some((weapon, ammo)) = Self::body_weapon(placement, tables) else {
            return 0;
        };
        if placement.is_vehicle {
            return weapon.range;
        }
        ai_node::HexComparator::person_range(weapon.range, ammo.map(|ammo| ammo.range))
    }

    /// M12 (P1-17): how wide a disc a WALKING combat class may choose its firing cell from --
    /// `sub_59FD00`'s `sub_5B5280`/`sub_527720`/`sub_5B55B0`/`sub_5B56C0` chain, assembled out of
    /// this port's own numbers.
    ///
    /// The arithmetic itself is [`crate::logic::ai_node::walk_candidate_radius`], whose doc carries
    /// the disassembly. What this seam does is decide WHERE each of its five inputs comes from:
    ///
    /// | engine | here |
    /// |---|---|
    /// | `sub_5B5280` -- the body's move points | [`PopulationPlacement::current_mp`] |
    /// | `sub_527720(2*pi)` -- a full sweep, priced | [`crate::logic::ai_node::angle_mp`] with [`crate::logic::unit_inv::UnitInv::turn_threshold_radians`] (`8` MP on shipped data) |
    /// | `dword_703EA4` | [`crate::logic::unit_inv::UnitInv::mps_for_pose_change`] (`7`) |
    /// | `sub_5B55B0(id, mode)` -- one shot, in three fire modes | [`shot::mp_cost`] |
    /// | `sub_516510` -- the price of one hex | the body's own `mp_per_hex` snapshot, the same one a walked hex debits |
    ///
    /// **Девиации больше нет.** `sub_537EF0` (`0x537EF0`-`0x537F34`, read whole) divides
    /// `mp_to_shot` by `autoshot_mps_factor` for mode `2` with **no `qty_in_auto_shot > 1`
    /// gate** — прежняя редакция [`shot::mp_cost`] этот гейт добавляла (домысел с тултипа),
    /// и здесь его приходилось обходить повторным делением. Теперь цена отвечает так же,
    /// как движок: один вызов, без ветки.
    ///
    /// Without a `unit_inv.txt` (a test scene, a level loaded without assets) there is no reserve to
    /// compute and this answers `0`, which is the engine's own "choose no cell this turn".
    #[must_use]
    pub(in crate::level::scene) fn ai_walk_radius(&self, body: usize) -> i32 {
        let Some(placement) = self.try_body(body) else {
            return 0;
        };
        let (Some(unit_inv), Some(movement)) = (self.unit_inv, placement.movement.as_ref()) else {
            return 0;
        };
        let full_turn_mp =
            ai_node::angle_mp(std::f32::consts::TAU, unit_inv.turn_threshold_radians());
        // `sub_5B55B0` on a body with nothing usable in its hands reserves nothing.
        let shot_mp =
            Self::body_weapon(placement, &self.item_tables).map_or([0; 3], |(weapon, _)| {
                // The ladder's own order: mode 0, then 2, then 1 (`0x59FD3E`/`0x59FD45`).
                [
                    shot::mp_cost(weapon, accuracy::FireMode::Aimed),
                    shot::mp_cost(weapon, accuracy::FireMode::Autoshot),
                    shot::mp_cost(weapon, accuracy::FireMode::Snapshot),
                ]
            });
        ai_node::walk_candidate_radius(
            placement.current_mp.unwrap_or(0),
            full_turn_mp,
            unit_inv.mps_for_pose_change,
            shot_mp,
            movement.mp_per_hex,
        )
        .radius
    }

    /// M12 (P1-17): what `AssaultHexComparator` finds in this body's hands --
    /// [`crate::logic::ai_node::AssaultArmament`], whose doc carries the disassembly for every field.
    ///
    /// Three sources, all of them already read by this port for other reasons:
    ///
    /// * a firearm with a cartridge -> `basic_damage` of both rows summed, and the CARTRIDGE's
    ///   `damage_falloff`. `sub_538050`/`sub_516A10(.., 5)` is [`Self::body_weapon`]'s own hand slot.
    /// * a grenade in the hands -> `strength / grenade_distance_factor` (`sub_527CC0`).
    ///   [`PopulationPlacement::strength`] carries the base column only -- the original's
    ///   `sub_516760` adds a live modifier this port does not model, which that field's own doc
    ///   already records -- so the throw comes out slightly short for an implanted body.
    /// * anything else, including **every vehicle**, -> `None` and the `5.0` tail. The engine's own
    ///   vehicle branch dereferences a null `this` twice and takes an access violation; not
    ///   reproduced, recorded in `oracle/KNOWN_DIVERGENCES.md`.
    #[must_use]
    pub(in crate::level::scene) fn ai_assault_armament(
        placement: &PopulationPlacement,
        tables: &ItemTables,
        unit_inv: Option<&crate::logic::unit_inv::UnitInv>,
    ) -> ai_node::AssaultArmament {
        if placement.is_vehicle {
            return ai_node::AssaultArmament::None;
        }
        if let Some((weapon, Some(ammo))) = Self::body_weapon(placement, tables) {
            #[expect(
                clippy::cast_precision_loss,
                reason = "the column is an f32 in the original; this port parses it as an int"
            )]
            let falloff = ammo.damage_falloff as f32;
            return ai_node::AssaultArmament::Firearm {
                damage: weapon.basic_damage + ammo.basic_damage,
                falloff,
            };
        }
        // `sub_4FB390` type `4`. The hand group is the same one `carried::armed_slot` scans.
        let held = placement
            .inventory
            .iter_group(crate::logic::death::Group::Hands)
            .find_map(|(_slot, item)| item.grenade(tables));
        match (held, placement.strength, unit_inv) {
            (Some(_), Some(strength), Some(inv)) if inv.grenade_distance_factor != 0.0 => {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "the engine's own `cvtdq2ps` at 0x527CDE"
                )]
                let strength = strength as f32;
                ai_node::AssaultArmament::Grenade {
                    throw_distance: strength / inv.grenade_distance_factor,
                }
            }
            _ => ai_node::AssaultArmament::None,
        }
    }

    /// M9: draw this body's NEXT patrol point -- `thinkPatrol`'s "дошел до заданной точки -
    /// выбирает новую" (`sub_5A13D0`, tail read in full, recon note `0x5A13D0`).
    ///
    /// **The pick is uniformly random** -- the original builds the candidate set with `sub_55C270`
    /// (a `PathUtilsDetail::PassFieldCalcer` handed to slot 4 of the entity's vtable) and then calls
    /// `sub_5B54A0`, whose whole body is `vec[sub_510C20(len)]`: a uniform integer draw, no
    /// comparator. `HexComparator` and its four subclasses belong to `thinkAttack`, not here. That
    /// half is read and settled.
    ///
    /// **What bounds the set IS settled as of M10: the body's own hex budget** -- recon note
    /// `0x55D3B0`, and no longer a choice by analogy. `sub_55C270` hands its `PassFieldCalcer` to
    /// slot 4 of the entity's vtable, which is a double dispatch back into the calculator
    /// (`sub_55D3B0` for a person, `sub_55D4C0` for a vehicle); both then do
    /// `budget = moveStrategy->slot3()` -- `sub_581A90`/`sub_581B00`, the same
    /// [`crate::logic::movepoints::hex_budget`] the player's move-range outline is drawn from --
    /// and hand it to the wave `sub_55A080`, where it is the only limit in the loop
    /// (`dist <= budget` admits a cell, `dist == budget` marks the border).
    ///
    /// Two earlier readings are dead: `MPLimitDrv` does NOT bound the set (it is built only by
    /// `sub_5AD870`, the chain builder for a queued MOVE ACTIVITY, so it limits how far a body
    /// actually WALKS), and the `a4` argument that differs between the two call sites (`3` for the
    /// overlay, `0` here) is not the limit either -- it reaches the wave as `a4 & 1`, the flag that
    /// relaxes `sub_55AC80`'s occupancy test, not its distance test.
    ///
    /// ⚠️ Still unexplained by any of this: the `r4` live run had `loris` (an ordinary `patrol`
    /// body by data) crossing the whole map over three turns. Her budget is the same one that draws
    /// a move-range outline, so the bound above does not account for it.
    ///
    /// ⚠️ **What this replaces, and why it was wrong twice over.** Until M9 this filtered the
    /// candidates by [`PATROL_RADIUS`] and took the whole connected region (`reachable(u32::MAX)`).
    /// The radius is the group's ALERT range (`sub_596A40`, `22.0` for `PatrolEnemyNode` and `34.0`
    /// for `FixedEnemyNode`) and never chooses a destination; the unbounded region let a body pick
    /// a point across the map. Bounding by [`crate::logic::movepoints::hex_budget`] is the same
    /// number the player's own move-range outline is drawn from.
    ///
    /// `None` is "мне некуда ходить!!!" -- the empty set, on which the caller ends the turn.
    #[must_use]
    pub(in crate::level::scene) fn ai_patrol_draw(&mut self, body: usize) -> Option<usize> {
        let budget = self.body_budget_hexes(body);
        if budget == 0 {
            return None;
        }
        let sealed = self.sealed_grid.as_ref()?;
        let mover = self.try_body(body)?;
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, mover.hex, occupant_lookup(&occupancy));
        let candidates: Vec<usize> = field
            .reachable(budget)
            .filter(|&hex| hex != mover.hex)
            .collect();
        if candidates.is_empty() {
            return None;
        }
        Some(candidates[self.rng.next_below(candidates.len() as u32) as usize])
    }

    /// M12 (P1-14): the cells of a trading bot's zone -- `sub_5B47D0(this + 32, 10, this + 40)`.
    ///
    /// `sub_598390` expands this ONCE, when the node is read, and the bot never leaves the result
    /// for the rest of the level. [`crate::logic::ai_node::candidate_disc`] is that function --
    /// already ported for the `fixed` leaf's post disc, half-open scan, real `sqrt` and all -- so
    /// this is a call and not a second implementation.
    #[must_use]
    pub(in crate::level::scene) fn bot_zone_cells(&self, zone: ai_bot::BotZone) -> Vec<usize> {
        let Some(grid) = self.grid.as_ref() else {
            return Vec::new();
        };
        let Some((cx, cy)) = grid.coords(zone.home) else {
            return Vec::new();
        };
        let (Ok(cx), Ok(cy)) = (i32::try_from(cx), i32::try_from(cy)) else {
            return Vec::new();
        };
        ai_node::candidate_disc((cx, cy), zone.radius, grid.width, grid.height)
            .into_iter()
            .filter_map(|(x, y)| grid.index(x, y))
            .collect()
    }

    /// M12 (P1-12): `sub_598AB0` -- event `5` of `CivilianNode`'s observer, "somebody hit ME".
    ///
    /// **This is the only sense a civilian has in the whole engine.** `sub_59AD60` decodes two
    /// event ids and no more: `5` (this) and `6` (a noise within `10.0` units, which makes the
    /// body start talking and changes no state at all). There is no death handler, no vision
    /// handler and no ally-alarm handler anywhere in the class, so until a bullet lands on a
    /// civilian it does not know a fight is happening.
    ///
    /// Raised only for bodies that actually run a `CivilianNode`; a hit on anybody else has no
    /// reader.
    ///
    /// ⚠️ **Only the SHOT path calls this.** A civilian caught by a grenade or an explosion is not
    /// told, because those paths do not resolve a single "who did this to me" body the way
    /// [`Self::fire_between`] does. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    pub(in crate::level::scene) fn note_civilian_hit(&mut self, shooter: usize, victim: usize) {
        if !matches!(
            self.try_body(victim).map(|p| &p.behaviour),
            Some(ai_table::Behaviour::RandomNpc(_))
        ) {
            return;
        }
        let Some(faction) = self
            .try_body(shooter)
            .and_then(|placement| turn::side_of_team(&placement.team))
            .map(turn::Side::code)
        else {
            return;
        };
        let Some(away) = self.civilian_away_from(victim, shooter) else {
            return;
        };
        if let Some(placement) = self.try_body_mut(victim) {
            placement.civilian_hit = Some(ai_node::CivilianAttacker {
                faction,
                away,
                // `sub_597BA0` evaluated at the moment of the hit -- always false in this port,
                // see `AiWorld::civilian_weapon_nearby`.
                weapon_nearby: false,
            });
        }
    }

    /// M12 (P1-12): `CheckPoints` slot 3 for a `randomNPC(<n>)` body -- the point it is walking to,
    /// drawn on the spot if it has none yet.
    ///
    /// `wait` is always `false` here and that is measured, not defaulted: see
    /// [`crate::logic::checkpoints::CheckPoint`]. It is why the pause states `5`/`2` of
    /// `CivilianNode` are live code that the shipped `randomNPC` data can never trigger.
    pub(in crate::level::scene) fn civilian_point(
        &mut self,
        body: usize,
    ) -> Option<crate::logic::checkpoints::CheckPoint> {
        if let Some(point) = self
            .try_body(body)
            .and_then(|placement| placement.civilian_point)
        {
            return Some(point);
        }
        self.civilian_next_point(body);
        self.try_body(body)
            .and_then(|placement| placement.civilian_point)
    }

    /// M12 (P1-12): `CheckPoints` slot 5 -- `CircleCheckPoints::operator++` (`sub_523EF0`), a fresh
    /// draw in the square of `+-spread` around the cell this body was PLACED on.
    ///
    /// The engine's loop tests only the map bounds, so a drawn cell may well be unwalkable; that is
    /// caught downstream by the route coming back empty, which is exactly what makes state `3`
    /// re-draw up to ten times per attempt.
    pub(in crate::level::scene) fn civilian_next_point(&mut self, body: usize) {
        let spread = match self.try_body(body).map(|placement| &placement.behaviour) {
            Some(ai_table::Behaviour::RandomNpc(spread)) => *spread,
            _ => return,
        };
        let Some(grid) = self.grid.as_ref() else {
            return;
        };
        let (width, height) = (grid.width, grid.height);
        let Some(base) = self
            .try_body(body)
            .and_then(|placement| grid.coords(placement.spawn_hex))
        else {
            return;
        };
        let drawn = crate::logic::checkpoints::CirclePoints::new(base, spread).draw(
            width,
            height,
            &mut self.rng,
        );
        let point = drawn.and_then(|drawn| {
            // Re-borrowed rather than held across the draw: `self.rng` is taken mutably above.
            let cell = self.grid.as_ref()?.index(drawn.cell.0, drawn.cell.1)?;
            Some(drawn.as_check_point(cell))
        });
        if let Some(placement) = self.try_body_mut(body) {
            placement.civilian_point = point;
        }
    }

    /// M12 (P1-12): `sub_5993A0`'s projection -- this body's own cell in world XY plus
    /// `range * direction`, taken back to a cell by `sub_40E9F0`.
    ///
    /// `None` reproduces the engine's own three rejections in one: off the map, or a cell whose
    /// `+52` (the "occupied" word of the 56-byte grid record) is set.
    pub(in crate::level::scene) fn civilian_projected_cell(
        &self,
        body: usize,
        away: [f32; 3],
        range: i32,
    ) -> Option<usize> {
        let here = self.try_body(body)?.hex;
        let (x, y) = self.grid.as_ref()?.coords(here)?;
        let world = crate::logic::hex::hex_to_world(x, y, 0.0);
        #[expect(
            clippy::cast_precision_loss,
            reason = "the engine's own `cvtdq2ps` on the same int scalar"
        )]
        let range = range as f32;
        self.civilian_walkable(world[0] + range * away[0], world[1] + range * away[1])
    }

    /// M12 (P1-12): the same test for the fallback's integer `(dx, dy)` offset from the current
    /// cell -- `sub_5993A0`'s second half.
    pub(in crate::level::scene) fn civilian_offset_cell(
        &self,
        body: usize,
        dx: i32,
        dy: i32,
    ) -> Option<usize> {
        let here = self.try_body(body)?.hex;
        let grid = self.grid.as_ref()?;
        let (x, y) = grid.coords(here)?;
        let x = usize::try_from(i64::try_from(x).ok()? + i64::from(dx)).ok()?;
        let y = usize::try_from(i64::try_from(y).ok()? + i64::from(dy)).ok()?;
        let cell = grid.index(x, y)?;
        self.civilian_cell_is_free(cell).then_some(cell)
    }

    /// A world point taken back to a cell index, refusing the ones the engine refuses.
    pub(in crate::level::scene) fn civilian_walkable(&self, wx: f32, wy: f32) -> Option<usize> {
        let cell = self.sealed_grid.as_ref()?.world_to_hex(wx, wy)?;
        self.civilian_cell_is_free(cell).then_some(cell)
    }

    /// The engine's `*(cells + 56 * index + 52) != 0` rejection, as this port spells it: a cell
    /// somebody already stands on.
    pub(in crate::level::scene) fn civilian_cell_is_free(&self, cell: usize) -> bool {
        !self
            .bodies()
            .any(|(_, placement)| placement.hex == cell && !placement.is_gone())
    }

    /// M12 (P1-12): the body scan of `sub_598550` -- the first LIVING body whose faction code is in
    /// this civilian's grudge mask and which it can actually shoot at from here.
    ///
    /// The engine's own test is `sub_516670(entity) & *(node + 56)` followed by `sub_528330`, a
    /// can-I-shoot-at-all question (a weapon, rounds and the move-point price -- no line of fire,
    /// see [`Self::ai_can_fire`]); that seam is this port's answer and is the same one every other
    /// node uses.
    pub(in crate::level::scene) fn civilian_hostile_in_sight(
        &self,
        body: usize,
        factions: u32,
    ) -> Option<usize> {
        if factions == 0 {
            return None;
        }
        self.bodies()
            .find(|&(index, placement)| {
                index != body
                    && !placement.is_gone()
                    && turn::side_of_team(&placement.team)
                        .is_some_and(|side| side.code() & factions != 0)
                    && self.ai_can_fire(body, index)
            })
            .map(|(number, _)| number)
    }

    /// M11: the world point of a hex INDEX, for the two distance tests the assault node's inputs
    /// rest on ([`ALERT_RADIUS`] and [`NEAR_MISS_RADIUS`]).
    ///
    /// `z` is `0.0`: both engine tests square three differences, but every cell this is asked about
    /// is a floor cell on the same level as the body asking, and this port has no per-cell height
    /// to feed the third term. Said out loud because it is a simplification, not a reading.
    #[must_use]
    pub(in crate::level::scene) fn hex_world_point(&self, hex: usize) -> Option<[f32; 3]> {
        let (x, y) = self.grid.as_ref()?.coords(hex)?;
        Some(crate::logic::hex::hex_to_world(x, y, 0.0))
    }

    /// M11: `sub_5A44A0` -- "в меня стреляли", raised on every body a shot came near.
    ///
    /// PROVED BY DISASSEMBLER (`0x5A44A0`, the flag's only writer, read whole): the body remembers
    /// the SHOOTER's cell when the shot landed within [`NEAR_MISS_RADIUS`] of it **or** it was the
    /// shot's own target, and never when the shooter is itself.
    ///
    /// The one part of that function this cannot do here is its state gate (`2 <= state <= 4`
    /// refuses the write) -- see [`PopulationPlacement::shot_at_from`];
    /// [`crate::logic::ai_turn::AiSide`] applies it, because it is the only place that can see the
    /// node's state.
    ///
    /// Only an assault node ever reads the flag, so raising it on every body is harmless and keeps
    /// this out of the business of guessing which class a body has.
    pub(in crate::level::scene) fn note_shot_landed(
        &mut self,
        shooter: usize,
        impact: [f32; 3],
        target: Option<usize>,
    ) {
        let Some(shooter_hex) = self.body_hex(shooter) else {
            return;
        };
        let noticed: Vec<usize> = self
            .bodies()
            .filter(|(index, placement)| {
                *index != shooter
                    && !placement.is_gone()
                    && (target == Some(*index)
                        || distance3(placement.position, impact) < NEAR_MISS_RADIUS)
            })
            .map(|(index, _)| index)
            .collect();
        for index in noticed {
            self.body_mut(index).shot_at_from = Some(shooter_hex);
        }
    }

    /// M9: the route to a patrol point already drawn -- `thinkPatrol`'s "идем в заданную точку".
    ///
    /// `None` is the original's empty-route case (`sub_55C2E0` returning nothing), on which it puts
    /// the stored point back where the body stands instead of ending the turn.
    #[must_use]
    pub(in crate::level::scene) fn ai_patrol_path(
        &mut self,
        body: usize,
        target: usize,
    ) -> Option<Vec<usize>> {
        let sealed = self.sealed_grid.as_ref()?;
        let mover = self.try_body(body)?;
        if mover.hex == target {
            return None;
        }
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, mover.hex, occupant_lookup(&occupancy));
        let sealed = self.sealed_grid.as_ref()?;
        let path = field.path_to(sealed, target)?;
        if path.is_empty() {
            return None;
        }
        Some(path)
    }

    /// The move-range budget IN HEXES of an arbitrary body -- [`Self::overlay_anchor_budget_hexes`]
    /// for a body named by index rather than by whatever the overlay is anchored on.
    ///
    /// Out of combat the original's own short-circuit makes every reachable hex accessible
    /// (`sub_530530`), which is why the combat test comes first here too.
    #[must_use]
    pub(in crate::level::scene) fn body_budget_hexes(&self, body: usize) -> u32 {
        if !self.combat_mode {
            return u32::MAX;
        }
        let Some(placement) = self.try_body(body) else {
            return 0;
        };
        let Some(movement) = placement.movement.as_ref() else {
            // A body with no movement snapshot at all -- a vehicle, until M9's tech work lands.
            return 0;
        };
        movepoints::hex_budget(
            placement.current_mp.unwrap_or(0),
            movement.mp_per_hex,
            movement.overloaded,
        )
    }

    /// The mirror image -- the reachable hex that gets `body` FURTHEST from `from`, which is
    /// what a panicking body does (`sub_5B8C20`: flee builds a candidate list and queues a move).
    #[must_use]
    pub(in crate::level::scene) fn ai_route_away_from(
        &self,
        body: usize,
        from: usize,
    ) -> Option<(usize, Vec<usize>)> {
        self.ai_route(body, from, false)
    }

    /// The shared body of the two: score every reachable hex by its distance to `other` and take
    /// the extreme, `toward` deciding which end.
    #[must_use]
    pub(in crate::level::scene) fn ai_route(
        &self,
        body: usize,
        other: usize,
        toward: bool,
    ) -> Option<(usize, Vec<usize>)> {
        let sealed = self.sealed_grid.as_ref()?;
        let mover = self.try_body(body)?;
        let anchor = Vec3::from_array(self.try_body(other)?.position);
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, mover.hex, occupant_lookup(&occupancy));
        let distance =
            |hex: usize| Vec3::from_array(sealed.hexes[hex].center).distance_squared(anchor);
        // Every hex the field can reach at all. The move-point budget is applied by
        // `MovingBody::start` afterwards, exactly as it is for the player's own click: the route
        // may be longer than this turn's points and is then walked as far as they go.
        let candidates = field.reachable(u32::MAX).filter(|&hex| hex != mover.hex);
        let best = if toward {
            candidates.min_by(|&a, &b| {
                distance(a)
                    .partial_cmp(&distance(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        } else {
            candidates.max_by(|&a, &b| {
                distance(a)
                    .partial_cmp(&distance(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        }?;
        // Standing still is not a move: if nothing reachable improves on where the body already
        // stands, there is no route in the sense the node means.
        let here = distance(mover.hex);
        let improved = if toward {
            distance(best) < here
        } else {
            distance(best) > here
        };
        if !improved {
            return None;
        }
        let path = field.path_to(sealed, best)?;
        if path.is_empty() {
            return None;
        }
        Some((best, path))
    }
}
