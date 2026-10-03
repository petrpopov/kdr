//! Тактика: кольцо быстрого доступа и предмет в руках.

use crate::level::scene::*;

impl GameScene {
    /// F5 — the `B` key's own branch at `0x56A59D` of
    /// `GameFormDetail::UsualInputManager::update`, which is these three calls in this order
    /// [ДИЗ, `docs/audit/recon-keyboard-bindings.md` §3.1]:
    ///
    /// ```text
    /// call 0x538050   ; body -> its storage
    /// call 0x516c40   ; getter:  return *(storage + 72)
    /// neg / sbb / inc ; = (value == 0)
    /// call 0x51fc00   ; setter:  field = !value, then notification 0x1F
    /// ```
    ///
    /// ⛔ **That branch opens no screen** — none of `sub_47B760`, `sub_550850`, `sub_550960`,
    /// `sub_550AC0`, which is everything the original opens screens with, is called in it. [ДИЗ],
    /// same section. Until F5 this port had both `B` and HUD button `13` opening
    /// `InventoryScreen`; `I` is the one and only way in.
    ///
    /// ⚠️ That HUD button `13` (`sub_56B780`) is the SAME chain is a separate, weaker claim: it
    /// lives in §3.2, headed "Подтверждения из HUD [ВЫВ]" — Hex-Rays pseudocode. This port wires
    /// both entries here on the strength of that reading, and says so rather than calling it
    /// disassembled.
    ///
    /// The notification (`0x1F`) is what makes `GameFormDetail::QuickSlotSelector` refresh the
    /// panel; this port's HUD is rebuilt from [`Self::hud_state`] every frame, so there is nothing
    /// to raise.
    ///
    /// Does nothing without a selection — `sub_538050` is called on the SELECTED body and there is
    /// no other storage to flip.
    ///
    /// 2026-08-14, round 3: raising the flag also SEATS the cursor — see
    /// [`Self::seat_fast_access_cursor`]. Without that step `sub_516A10`'s empty-cursor fall-back
    /// left the gun in the hands active right after `B`, which is the owner's own words: «при
    /// выборе рюкзака кнопкой `B` всё равно виден пистолет в руках».
    pub fn toggle_fast_access(&mut self) {
        let Some(index) = self.selected else {
            return;
        };
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.fast_access = !placement.fast_access;
        let on = placement.fast_access;
        eprintln!(
            "kdr level {}: body #{index} active item source = {} (storage+72, sub_56B780)",
            self.level_name,
            if on {
                "быстрый доступ"
            } else {
                "руки"
            }
        );
        if on {
            self.seat_fast_access_cursor(index);
        }
    }

    /// The first step of the quick-access cursor, taken the moment the flag goes up ≙ what
    /// `UsualFastAccessStrategy`'s constructor `sub_57F180` does.
    ///
    /// `sub_516A10` builds the strategy LAZILY, on the first call made with the flag raised
    /// (`*(inv + 0x11C) = sub_580740(0, *(inv + 0x114))`, [ДИЗ `0x516A25`..`0x516A3E`]), and the
    /// constructor's last act is a full cursor step:
    ///
    /// ```text
    /// sub_57F180(this, owner):
    ///     *(this+2) = nullptr;                    // cursor empty
    ///     sub_514900(owner, observer, 27/28);     // inventory-change subscriptions
    ///     v5 = { ForwardIterator::vftable, 2047, ... };
    ///     sub_5830C0(v5);                         // <<< the step, IN THE CONSTRUCTOR
    ///     *(this+2) = v6;                         // cursor = the first accepted candidate
    /// ```
    ///
    /// ⚠️ **[ВЫВ], not [ДИЗ].** That body is Hex-Rays pseudocode
    /// only the two addresses `0x57F180`/`0x5830C0`
    /// and the call between them are disassembled. It is not being passed off as measured.
    ///
    /// [ВЫВОД ПОРТА] **A cursor that is already seated is left alone.** The original's strategy is
    /// built once and outlives any number of `B` presses — `sub_51FC00` writes `+72` and raises
    /// notification `0x1F`, and nothing traced destroys the object at `+0x11C` (the recon's own
    /// `UNRESOLVED-5`), so re-entering quick access should return the SAME item rather than the
    /// first one. This port has no strategy object; `fast_access_slot == None` (or pointing outside
    /// the ring, e.g. at a slot since emptied) is what stands in for "no strategy yet", and that is
    /// the only state this seats.
    ///
    /// ⛔ **The fall-back to the hands is NOT removed here.** An empty ring leaves the cursor
    /// `None`, and [`Self::active_item_slot`] then takes `0x516A4F test eax,eax / je 0x516A81`
    /// exactly as before — "the backpack is empty, what is in the hands stays active". That branch
    /// is disassembled and stays.
    pub(in crate::level::scene) fn seat_fast_access_cursor(&mut self, index: usize) {
        let Some(placement) = self.try_body(index) else {
            return;
        };
        let ring = Self::fast_access_ring(placement);
        if placement
            .fast_access_slot
            .is_some_and(|slot| ring.contains(&slot))
        {
            return;
        }
        // Forward order, i.e. the same end `sub_5830C0` (the constructor's own direction) enters
        // from — [`Self::cycle_fast_access`]'s `next == true` arm picks the identical element.
        let Some(first) = ring.first().copied() else {
            return;
        };
        self.body_mut(index).fast_access_slot = Some(first);
    }

    /// F5 ≙ `sub_516A10` (`0x516A10`), "give me this body's ACTIVE item **if its class passes
    /// `mask`**" — reduced to the slot, because a slot is what every caller in this port can act on.
    ///
    /// The whole function, disassembled:
    ///
    /// ```text
    /// 0x516a1f  cmp  [esi+0x48], 1        ; the +72 flag `B` toggles
    /// 0x516a23  jne  0x516a81             ; != 1 -> the hands
    /// 0x516a44  call [eax+0xc]            ; FastAccessStrategy::current()
    /// 0x516a4f  test eax,eax / je 0x516a81; EMPTY CURSOR -> the hands as well
    /// 0x516a81  mov  eax,[esi+0x3c] / mov esi,[eax+0xc]   ; slots[3] = group 3, the hands
    /// 0x516a8b  call 0x5164e0 / call 0x4fb390             ; item -> ThingInfo -> class
    /// 0x516a99  test [ebp+8], eax / je 0x516aa5           ; class & MASK, else nullptr
    /// ```
    ///
    /// So [`PopulationPlacement::fast_access`] down means slot `3` whatever else the body carries,
    /// up means [`PopulationPlacement::fast_access_slot`] — and the mask is asked of BOTH, which is
    /// why half the original's callers spell it `sub_516A10(inv, 1)`: "the active item, if it is a
    /// weapon". [`crate::logic::carried::class`] holds the eleven bits and the masks worth a name.
    ///
    /// ⛔ **A raised flag does NOT mean "look in the backpack only"** [ДИЗ, `0x516A51 je 0x516A81`]:
    /// a cursor pointing at nothing falls back to the hands, exactly as the lowered flag does. This
    /// port asserted the opposite until 2026-08-14 and answered `None` there.
    ///
    /// # One reading this port had to make (the recon does not say)
    ///
    /// * **A cursor over an EMPTY slot counts as a cursor pointing at nothing**, i.e. it takes the
    ///   same fall-back to the hands the null `current()` takes, rather than creeping to the
    ///   nearest occupied slot. The original's strategy holds an iterator into the storage and
    ///   nothing traced says what it does when the slot under it is emptied. [ВЫВОД ПОРТА]
    #[must_use]
    pub fn active_item_slot(&self, body: usize, mask: i32) -> Option<usize> {
        Self::active_item_slot_of(self.try_body(body)?, mask)
    }

    /// [`Self::active_item_slot`] against a body that is already borrowed.
    #[must_use]
    pub(in crate::level::scene) fn active_item_slot_of(
        placement: &PopulationPlacement,
        mask: i32,
    ) -> Option<usize> {
        let cursor = if placement.fast_access {
            placement
                .fast_access_slot
                .filter(|slot| placement.inventory.slot(*slot).is_some())
        } else {
            None
        };
        // `0x516A81`: the hands are both the lowered flag's answer AND the raised flag's fall-back.
        let slot = match cursor {
            Some(slot) => slot,
            None => placement
                .inventory
                .iter_group(crate::logic::death::Group::Hands)
                .next()
                .map(|(slot, _item)| slot)?,
        };
        placement
            .inventory
            .slot(slot)
            .filter(|item| item.matches_class(mask))
            .map(|_item| slot)
    }

    /// ≙ ответ, которым `sub_548020` кормит ОБЕ свои половины: активный предмет
    /// (`sub_516A10(inv, 0x305)` — [`Self::active_item_slot_of`] с любой маской), прошедший
    /// шестиклассный фильтр рук ([`crate::logic::carried::fits_in_hands`], ≙ `sub_52D0E0`),
    /// разрешённый до [`crate::logic::hold::HeldItem`] — то есть до колонки матрицы видов И
    /// до пропа `.SKIN` сразу. Именно поэтому колонка и модель не могут разойтись: у
    /// оригинала это один вызов (`sub_449850` = «Person::set weapon class + model name»).
    ///
    /// `None` — активного предмета, который можно ДЕРЖАТЬ, нет: обе половины `sub_548020`
    /// уходят в ветку пустых рук (маска `0x01` = [`hold::EMPTY_HANDS_CLASS`]).
    #[must_use]
    pub(in crate::level::scene) fn active_held_item(
        placement: &PopulationPlacement,
        tables: &ItemTables,
    ) -> Option<crate::logic::hold::HeldItem> {
        let slot = Self::active_item_slot_of(placement, carried::class::ANY)?;
        let item = placement.inventory.slot(slot)?;
        if !carried::fits_in_hands(item) {
            return None;
        }
        hold::resolve_as(tables, item.sys_name()?, item.table()?)
    }

    /// ≙ `sub_516A10(storage, 1)` for a body that carries its weapon as an ITEM: the active item's
    /// slot when that item is a weapon whose row the tables still carry, and the rounds in it.
    ///
    /// This is what every firing path asks now, and it is the one place the "active item" and the
    /// "magazine" answers are kept in step — `EntityShootManager` (`sub_5AE2E0`) reaches the
    /// magazine THROUGH the same item it fires (`0x5AE327 push 1` / `0x5AE332 call 0x516A10`), so a
    /// port that resolved the weapon from the active item and the magazine from the hands could
    /// debit a gun it did not fire.
    ///
    /// `None` for a vehicle (its gun is a `tech.txt` row, not an item — [`Self::body_weapon`]), for
    /// an active item that is not a weapon, and for a weapon whose `sys_name` the table no longer
    /// carries.
    #[must_use]
    pub(in crate::level::scene) fn active_weapon_slot_of(
        placement: &PopulationPlacement,
        tables: &ItemTables,
    ) -> Option<(usize, Option<i32>)> {
        let slot = Self::active_item_slot_of(placement, carried::class::WEAPON)?;
        let item = placement.inventory.slot(slot)?;
        item.weapon(tables)?;
        let rounds = match item {
            carried::Carried::Weapon { rounds, .. } => *rounds,
            _ => None,
        };
        Some((slot, rounds))
    }

    /// ≙ `sub_516A10(storage, 772)` — the item a THROW leaves with, as its slot.
    ///
    /// `ThingThrowManager` (`sub_5AE600`) asks for the active item with the throwing mask, and the
    /// second step of `AttackCursorMgr` (`sub_571250`, and its click `sub_568EB0`) prices a throw
    /// off the same call (`docs/audit/recon-active-item-consumers.md` §1.1/§1.2). `772` is
    /// `4 | 256 | 512` ([`carried::class::THROWN`]) — grenade, camera and shield are ONE branch in
    /// the original and the recon could not split the three (its `UNRESOLVED-4`), so this port does
    /// not split them either.
    ///
    /// ⛔ **Not `carried::grenade_slot`.** That reads slot `3`, the hands, which is what the whole
    /// throw path asked until 2026-08-14: a grenade under the quick-access cursor was drawn on the
    /// panel and could not be thrown, and a grenade in the hands was thrown even when the cursor
    /// stood on a gun. Both were named in `oracle/KNOWN_DIVERGENCES.md`, `## F5`.
    ///
    /// An active item that is not throwable answers `None`, and every caller refuses the throw
    /// outright — the same early `nullptr` return the shot takes on a non-weapon.
    #[must_use]
    pub(in crate::level::scene) fn throw_item_slot_of(
        placement: &PopulationPlacement,
    ) -> Option<usize> {
        Self::active_item_slot_of(placement, carried::class::THROWN)
    }

    /// The RING the quick-access cursor walks — the occupied slots `sub_5830C0`/`sub_582F50`
    /// will actually stop on, in ascending slot order.
    ///
    /// Three of the cursor step's four conditions, in the order the disassembly runs them
    ///
    /// | # | original | here |
    /// |---|---|---|
    /// | 1 | `sub_4FB390(...) & 2047` — the class mask | not a filter at all: `2047` passes every class ([`crate::logic::carried::class`] holds eleven bits), so nothing is spelled for it |
    /// | 3 | `sub_527F80(2, body, thing, 3, 0, 0)` → `sub_52D0E0(thing, 3)` | [`carried::fits_in_hands`] |
    /// | 4b | **the candidate is not the item currently IN THE HANDS** | the [`crate::logic::death::Group::Hands`] slot is dropped |
    ///
    /// # Why the hands drop out, and why dropping the SLOT is the same thing
    ///
    /// ⛔ **Not because group `8` excludes them.** It does not: `0x520636 cmp eax,8` /
    /// `0x52063B lea edx,[eax-7]` makes the group's lower bound `1`, so slot `3` is inside the
    /// range [ДИЗ]. The hypothesis that the bound was `4` is refuted by that very byte.
    ///
    /// What drops them is the FOURTH condition of the cursor step, which builds a SECOND iterator
    /// over group `3` and throws the candidate away when the two agree [ДИЗ]:
    ///
    /// ```text
    /// 0x583195  push 3                  ; group 3 = the hands
    /// 0x58319d  call 0x520630
    /// 0x5831bd  je   0x583223           ; hands empty -> candidate ACCEPTED
    /// 0x5831cf  mov  eax, [edx+4]       ; id of the item in the hands
    /// 0x5831d2  cmp  eax, [ecx+4]       ; id of the candidate
    /// 0x5831d5  jne  0x583223           ; different -> ACCEPTED; equal -> skipped
    /// ```
    ///
    /// The backward step `sub_582F50` carries the identical test (`push 3` @ `0x583045`) [ДИЗ].
    ///
    /// ⚠️ **The original compares an INSTANCE ID (`item+4`), this port drops a SLOT** — and the two
    /// are equivalent here, which is worth writing down so the next reader does not file it as a
    /// corner cut. `item+4` is the field the strategy's own serializer `sub_582BA0` writes on save
    /// and re-finds the object by on load, i.e. a stable per-instance id [ВЫВ, §2.2 of the recon].
    /// In this port an item lives in exactly ONE slot of one [`crate::logic::death::Inventory`]
    /// (`Inventory` owns its items; nothing hands the same instance to two slots), so "the
    /// candidate whose id equals the id of the item in slot 3" and "the candidate in slot 3" name
    /// the same single element of the ring. If items ever become shareable between slots, this has
    /// to go back to comparing an id.
    ///
    /// ⚠️ **Two conditions of `sub_5830C0` are still NOT reproduced** (both in
    /// `oracle/KNOWN_DIVERGENCES.md`, `## F5`): the weight/compatibility test `sub_52D0B0`, and the
    /// de-duplication `sub_583CD0` that collapses two equivalent items into ONE stop of the ring.
    ///
    /// [ВЫВОД ПОРТА] The ascending slot order is this port's convention — see
    /// [`Self::cycle_fast_access`], which documents that reading and the wrap-around alongside it.
    #[must_use]
    pub(in crate::level::scene) fn fast_access_ring(placement: &PopulationPlacement) -> Vec<usize> {
        let hands = crate::logic::death::Group::Hands.range(placement.inventory.slot_count());
        placement
            .inventory
            .iter_group(crate::logic::death::Group::Everything)
            .filter(|(slot, _item)| !hands.contains(slot))
            .filter(|(_slot, item)| carried::fits_in_hands(item))
            .map(|(slot, _item)| slot)
            .collect()
    }

    /// F5 ≙ `sub_56EFF0(hero, 0/1)` — the quick-access cursor one occupied slot along, which is
    /// what `[`/`]` and the two HUD arrows run.
    ///
    /// `next == true` is `sub_56EFF0(hero, 0)` ([`crate::level::hud::HudAction::NextItem`]), which
    /// is the `]` key and `up_arrow` (`j = 1`); `false` is `sub_56EFF0(hero, 1)`, the `[` key and
    /// `down_arrow` (`j = 2`). The arrow ↔ direction pairing is counter-intuitive and the two recon
    /// passes disagree about it — [`crate::level::hud::repeat_action`] carries both readings.
    ///
    /// ⛔ **Gated on [`PopulationPlacement::fast_access`].** For the two KEYS that gate is
    /// disassembled — `docs/audit/recon-keyboard-bindings.md` §2.2 [ДИЗ], "если режим быстрого
    /// доступа включён". For the two WIDGETS it is §3.2 [ВЫВ]: `sub_56DE20` runs case `1` and case
    /// `2` only under `sub_516C40(...) == 1`, and `GameFormDetail::QuickSlotSelector` greys both
    /// arrow widgets outside it. Hex-Rays pseudocode, not bytes.
    ///
    /// The walk is over [`Self::fast_access_ring`] — the occupied slots of group `8`
    /// ([`crate::logic::death::Group::Everything`] — slot `1` to the end, the backpack plus
    /// everything worn) that would fit in the hands
    /// ([`crate::logic::carried::fits_in_hands`]) **and are not the hands themselves**. That last
    /// exclusion is the owner's 2026-08-14 report ("при выборе `B` рюкзака мы не должны видеть
    /// предметы в руках") and it is the cursor step's own fourth condition, disassembled — see
    /// [`Self::fast_access_ring`] for the bytes and for why dropping the slot is equivalent to the
    /// original's id comparison.
    ///
    /// **That filter is the owner's own bug report, 2026-08-14: the cycle showed AMMUNITION.**
    /// The mask the original's strategy carries is `2047` and lets everything through
    /// what refuses a cartridge is the next condition
    /// of the same cursor step `sub_5830C0` — `sub_527F80(2, body, thing, 3, 0, 0)`, whose first
    /// act is `sub_52D0E0(thing, 3)`, the six-way whitelist of group 3. Ammunition, implants,
    /// armour, money and KEYS are out of the ring; a key is found by a separate automatic pass
    /// (`sub_566F50`) this port does not have.
    ///
    /// ⚠️ **Two more conditions of `sub_5830C0` are NOT reproduced** (both in
    /// `oracle/KNOWN_DIVERGENCES.md`, `## F5`): the weight/compatibility test `sub_52D0B0`, and the
    /// de-duplication `sub_583CD0` that collapses two items with the SAME `Info` into one stop of
    /// the ring.
    ///
    /// # Three readings this port made where the recon is silent
    ///
    /// * **[ВЫВОД ПОРТА] The order is ascending slot index.** §3.2 says only that the cursor
    ///   "итерируется `sub_520630(storage, it, 8, 2047)`", and says it under a [ВЫВ] heading;
    ///   nothing there fixes a direction. Ascending is what [`crate::logic::death::Inventory::iter_group`]
    ///   already walks in, so this is the port's own convention, not a recovered one.
    /// * **[ВЫВОД ПОРТА] The cursor wraps around.** Whether the original's strategy stops at the
    ///   ends or cycles is not in the recon; a cycle is chosen because a stop would make the arrows
    ///   silently dead at the ends, which is indistinguishable from the bug F5 exists to fix.
    /// * **[ВЫВОД ПОРТА] A cursor pointing nowhere enters the ring from the end the press came
    ///   from** (see the arm below).
    ///
    /// Returns whether the cursor moved, for the tests.
    pub(in crate::level::scene) fn cycle_fast_access(&mut self, next: bool) -> bool {
        let Some(index) = self.selected else {
            return false;
        };
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        if !placement.fast_access {
            return false;
        }
        let occupied = Self::fast_access_ring(placement);
        let Some(last) = occupied.len().checked_sub(1) else {
            // Nothing to point at; the cursor stays where it was rather than being cleared.
            return false;
        };
        let position = placement
            .fast_access_slot
            .and_then(|cursor| occupied.iter().position(|slot| *slot == cursor));
        let target = match position {
            // [ВЫВОД ПОРТА] a cursor that points nowhere (or at a slot since emptied) enters the
            // ring from whichever end the press came from.
            None => {
                if next {
                    occupied[0]
                } else {
                    occupied[last]
                }
            }
            Some(at) if next => occupied[(at + 1) % occupied.len()],
            Some(at) => occupied[(at + last) % occupied.len()],
        };
        self.body_mut(index).fast_access_slot = Some(target);
        // ⚠️ [ВЫВОД ПОРТА] **The message is an addition of this port.** `sub_56EFF0` posts nothing;
        // the original shows the new active item by REDRAWING `weapon_icon`/`ammo_desc`
        // (`sub_466B30` out of `WeaponSelector::visit`), which this port's panel now does too
        // ([`Self::hud_state`]). the redraw is the game channel, so this debug line
        // stays on STDERR only ([`Self::tech_note`]) — no live sender feeds it into the pane.
        //
        // ✅ 2026-08-14: it no longer lies. The shot (`Self::fire_between` →
        // `GameScene::body_weapon`), the reload and the fire-mode cycle all read the same
        // `sub_516A10` answer, so the item this line names is the item the trigger uses.
        //
        // It asks `sub_516A10` ([`Self::active_item_slot`]) with the "any class" mask rather than
        // re-reading `target`, so it is the same answer every consumer gets.
        let name = self
            .active_item_slot(index, carried::class::ANY)
            .and_then(|slot| self.body(index).inventory.slot(slot))
            .map_or_else(|| "—".to_owned(), |item| self.item_label(item));
        self.tech_note(format!("активный предмет: {name}"));
        true
    }

    /// 2026-08-14 (round 3) ≙ the whole of `sub_548020`'s prop arm, reduced to one number: which
    /// character kind body `index` should be drawing in its right hand RIGHT NOW.
    ///
    /// ```text
    /// 0x548089  test byte ptr [ebx+0x1c], 4   ; the "rebuild this part of the view" gate
    /// 0x548098  push 0x305                    ; mask 773
    /// 0x54809F  call 0x516a10                 ; <<< the ACTIVE ITEM, not slot 3
    /// 0x5480A6  je   0x5481eb                 ; no item -> the empty-hands arm
    /// 0x548105  call 0x449850                 ; Person::set weapon class + model name
    /// ```
    ///
    /// [ДИЗ], `docs/audit/recon-fastaccess-hands.md` §4. Slot `3` is not read in `sub_548020` at
    /// all — the hands only ever appear as `sub_516A10`'s own fall-back — which is why the prop and
    /// the panel icon can never disagree in the original, and did in this port.
    ///
    /// ⛔ **The mask is `0x305`, not [`carried::class::ANY`], and this port does not pretend to know
    /// its bits.** `773 = 772 | 1` — the throwing mask plus the weapon bit — and the recon marks the
    /// per-bit meanings unresolved (`UNRESOLVED-3`). What this asks for instead is
    /// [`Self::active_item_slot`] with `ANY` and then filters by
    /// [`crate::logic::carried::fits_in_hands`] — the six hand-holdable classes `sub_52D0E0`
    /// admits. On this port's item model the two answers coincide: every class `773` could name is
    /// hand-holdable, and every class it could not is refused by that filter. If a bit of `773` is
    /// ever decoded to mean something narrower, this is the line that has to learn it. [ВЫВОД ПОРТА]
    ///
    /// The model name comes from the ITEM, resolved here and now
    /// ([`crate::logic::hold::resolve_as`], the same call the load path makes), and only the
    /// name→kind hop reads a table ([`Self::prop_kinds`]). That is the whole of the owner's defect
    /// «оружие не рисуется в руке после перекладывания»: the previous shape looked the SLOT up in a
    /// per-body map built at load, so an item that changed slots fell out of it.
    ///
    /// The holding CLASS half of the same `sub_548020` call now rides the SAME
    /// per-frame diff — [`Self::take_held_kind_changes`] re-asks [`Self::active_held_item`] (the
    /// very answer this method resolves) and [`Self::reread_weapon_class`] re-resolves the pools
    /// when the column moved, so the column and the model can no longer disagree, exactly as they
    /// cannot in the original (one `sub_516A10` call, `sub_449850` sets both).
    #[must_use]
    pub(in crate::level::scene) fn active_prop_kind(&self, index: usize) -> Option<usize> {
        let placement = self.try_body(index)?;
        let slot = Self::active_item_slot_of(placement, carried::class::ANY)?;
        let item = placement.inventory.slot(slot)?;
        self.prop_kind_of(item)
    }

    /// The [`Self::prop_kinds`] lookup for ONE carried item: `hold_model` → drawn kind.
    ///
    /// Split out of [`Self::active_prop_kind`] because the load path resolves the very same two
    /// hops ([`crate::logic::hold::resolve_as`] then the `.SKIN`), and a reader comparing them
    /// should be able to see one against the other.
    ///
    /// `resolve_as`, not `resolve`: the TABLE is already known from the [`carried::Carried`]
    /// variant, so nothing is guessed (`hold::resolve`'s own doc: guessing gets `fiery_grenade`
    /// wrong).
    #[must_use]
    pub(in crate::level::scene) fn prop_kind_of(&self, item: &carried::Carried) -> Option<usize> {
        if !carried::fits_in_hands(item) {
            return None;
        }
        let resolved = hold::resolve_as(&self.item_tables, item.sys_name()?, item.table()?)?;
        let skin_logical = resolved.skin_logical?;
        self.prop_kinds.get(&skin_logical.to_lowercase()).copied()
    }

    /// Every body whose hand-prop disagrees with what the renderer was last told, paired with the
    /// kind it should be holding — and the record updated, so the next frame pushes nothing.
    ///
    /// A DIFF rather than a per-frame pin because swapping a prop reallocates the per-piece staging
    /// buffers on the GPU side (`crate::level::skin_pass::SkinPass::set_held_kind`); pushing every
    /// body every frame would rebuild every armed body's vertex buffers sixty times a second.
    ///
    /// ⚠️ The index is the [`PopulationPlacement`] index used as a CHARACTER index, which is the
    /// same convention every other override in this file already uses
    /// (`GpuLevel::set_character_transform_override`'s own doc says the two share an index).
    pub(in crate::level::scene) fn take_held_kind_changes(
        &mut self,
    ) -> Vec<(usize, Option<usize>)> {
        let mut changes = Vec::new();
        // `R4a1`: обход идёт по РЕЕСТРУ, а номера снимаются заранее — тело ниже правится, и
        // держать обход открытым нельзя.
        let numbers: Vec<usize> = self.body_numbers().collect();
        for index in numbers {
            // Та же кадровая проверка переспрашивает и КЛАСС — вторую половину
            // `sub_548020` (врата `0x548089` у оригинала запускают заново ОДИН запрос
            // `sub_516A10`, и `sub_449850` ставит класс И модель одним вызовом). У порта
            // перекладывание предмета по слотам меняет инвентарь в десятке мест; вместо
            // звонка из каждого писателя класс перечитывается здесь, у отбельного диффа,
            // который и так ходит по всем телам каждый кадр. `[ВЫВОД ПОРТА]` под question
            // «когда именно» — у движка тот же ответ: при следующей перестройке вида.
            let wanted_class = self
                .try_body(index)
                .filter(|placement| placement.weapon_class.is_some())
                .map(|placement| {
                    Self::active_held_item(placement, &self.item_tables)
                        .and_then(|item| item.class)
                        .unwrap_or(hold::EMPTY_HANDS_CLASS)
                });
            if wanted_class.is_some_and(|class| {
                self.try_body(index)
                    .is_some_and(|placement| placement.weapon_class != Some(class))
            }) {
                self.reread_weapon_class(index);
            }
            let wanted = self.active_prop_kind(index);
            let Some(placement) = self.try_body_mut(index) else {
                continue;
            };
            if placement.drawn_prop_kind == wanted {
                continue;
            }
            placement.drawn_prop_kind = wanted;
            changes.push((index, wanted));
        }
        changes
    }

    /// ≙ класс-плечо `sub_548020`, перезапущенное ПОСЛЕ смены инвентаря: у оригинала
    /// врата `0x548089` (`test byte [ebx+0x1c], 4`) всякий раз ведут к одному запросу
    /// `sub_516A10(inv, 0x305)`, и `sub_449850` ставит класс И модель одним вызовом. Проп
    /// подхватывает кадровый дифф ([`Self::take_held_kind_changes`], который сюда и приводит);
    /// здесь — колонка: пулы трёх блоков стойк, вето бега и цена гекса, тем же порядком
    /// шагов, что у [`Self::set_stance`].
    ///
    /// Тело без колонки (`weapon_class == None`: техника, неразрешённые кожа/виды) класс не
    /// имеет и не меняет. Неразрешившиеся пулы нового класса оставляют СТАРЫЙ (диагностика в
    /// stderr): пустой результат `resolve_idle_pools` — деградация данных, а не смена класса.
    pub(in crate::level::scene) fn reread_weapon_class(&mut self, index: usize) {
        let Some(placement) = self.try_body(index) else {
            return;
        };
        if placement.weapon_class.is_none() {
            return;
        }
        let class = Self::active_held_item(placement, &self.item_tables)
            .and_then(|item| item.class)
            .unwrap_or(hold::EMPTY_HANDS_CLASS);
        if placement.weapon_class == Some(class) {
            return;
        }
        let species_path = placement.animations.clone();
        let assets = Rc::clone(&self.assets);
        let mut diagnostics = BTreeSet::new();
        let Some(pools) = resolve_idle_pools(
            &assets,
            &species_path,
            class,
            &mut self.clip_caches,
            &mut diagnostics,
        ) else {
            for diagnostic in diagnostics {
                eprintln!("kdr level {}: {diagnostic}", self.level_name);
            }
            eprintln!(
                "kdr level {}: body #{index}: class {class:?} resolves no clip pools; the old \
                 column stays",
                self.level_name
            );
            return;
        };
        for diagnostic in diagnostics {
            eprintln!("kdr level {}: {diagnostic}", self.level_name);
        }
        let unit_inv = self.unit_inv;
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.weapon_class = Some(class);
        placement.run_clips_by_stance = [pools.stand.run.len(), pools.crouch.run.len()];
        // `sub_514A70` для текущей стойки (шаг 3 `set_stance`), затем `sub_545F70`: телу, чей
        // новый класс не тянет бег, бег гасится подстановкой шага — как после любой смены
        // экипировки.
        placement.can_run = placement.can_run_in(placement.stance);
        placement.gait =
            movepoints::set_gait(placement.gait, placement.gait, placement.can_run).gait;
        let (stance, gait) = (placement.stance, placement.gait);
        if let (Some(unit_inv), Some(movement)) = (unit_inv, placement.movement.as_mut()) {
            // `sub_583730`, та же формула, что перезапускают `set_gait`/`set_stance`.
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, gait, &unit_inv);
        }
        if let Some(body) = self.entities.payload_mut(index) {
            body.stance_pools = Some(pools.clone());
            // Рендеру — блок ТОЙ стойки, в которой тело стоит (тот же пуш, что у `set_stance`).
            self.pending_stance_pools
                .push((index, pools.for_stance(stance).clone()));
        }
        // Подсветка хода — `MP / mp_per_hex`, а цена только что сменилась (`set_gait`/`set_stance`
        // гасят её той же парой).
        self.invalidate_move_range();
    }
}
