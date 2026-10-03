//! Слои оверлея сетки: путь, волна, метки, якорный оверлей, маршрут под курсором.

use crate::level::scene::*;

impl GameScene {
    /// The hex [`Self::grid_overlay_layers`]'s `front`/`path` layers anchor from --
    /// [`Self::selected`]'s own hex when something is selected (task brief requirement 5: "оверлей
    /// от выделенного"), [`Self::squad_anchor_hex`] otherwise, so a session that never selects
    /// anything keeps the exact M5.3 preview it always had.
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_hex(&self) -> Option<usize> {
        self.selected_hex().or_else(|| self.squad_anchor_hex())
    }

    /// a: [`Self::overlay_anchor_hex`]'s OWN [`PopulationPlacement::movement`] snapshot --
    /// `None` whenever there is no anchor at all, OR whichever body stands on it never got one
    /// (`PopulationPlacement::movement`'s own doc: no `unit_inv.txt`, or a `tech.txt`/trader
    /// anchor). [`Self::cursor_route_cost`] reads this.
    ///
    /// **Fast path:** if [`Self::anchored_overlay`] is already cached for THIS exact anchor, reads
    /// [`AnchoredOverlay::anchor_movement`] straight off it -- zero allocation, that field's own doc
    /// has the review finding this exists to fix (a fresh, per-call
    /// [`Self::occupancy_by_hex`] allocation on every `cursor_route_cost` call, the exact
    /// double-allocation [`Self::grid_overlay_layers`] itself already went out of its way to avoid
    /// for `front`). **Slow path:** falls back to a direct, one-off [`Self::occupancy_by_hex`]
    /// lookup when there is no fresh cache to read yet (this is called before
    /// [`Self::grid_overlay_layers`] has ever run for the current anchor -- both this crate's own
    /// tests and a caller that only wants the anchor's OWN stats, not the whole overlay, can hit
    /// this path).
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_movement(
        &self,
    ) -> Option<&crate::logic::movepoints::CharacterMovement> {
        let index = self.overlay_anchor_index()?;
        self.try_body(index)
            .and_then(|placement| placement.movement.as_ref())
    }

    /// Which body the overlay anchor's hex holds -- the one
    /// lookup [`Self::overlay_anchor_movement`] and the live-MP readers below share, with the same
    /// cache fast path / [`Self::occupancy_by_hex`] slow path split that method's own doc describes.
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_index(&self) -> Option<usize> {
        let hex = self.overlay_anchor_hex()?;
        if let Some(anchored) = self.anchored_overlay.as_ref() {
            if anchored.anchor == hex {
                return anchored.anchor_index;
            }
        }
        let occupancy = self.occupancy_by_hex();
        let index = occupancy.get(hex).copied().flatten()?;
        usize::try_from(index).ok()
    }

    /// The overlay anchor's own LIVE movement-point balance
    /// ([`PopulationPlacement::current_mp`]) -- what every MP consumer in this scene now prices
    /// against, instead of the body's turn-start snapshot.
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_current_mp(&self) -> Option<i32> {
        self.try_body(self.overlay_anchor_index()?)
            .and_then(|placement| placement.current_mp)
    }

    /// The move-range budget, IN HEXES, of whoever stands on the overlay anchor --
    /// `sub_581A90`'s own `MP / mp_per_hex` over the LIVE balance
    /// ([`crate::logic::movepoints::hex_budget`], which also answers `0` for an overloaded body).
    ///
    /// **The combat check comes FIRST, before anything about the anchor is looked at.** This is
    /// `sub_530530`'s own short-circuit (`sub_5C3800() || cost <= budget + 1`, disassembled at
    /// `0x530550`): out of combat every reachable hex is accessible, whatever body the overlay is
    /// anchored on and whether or not this port could compute a real budget for it. An earlier
    /// revision asked for the movement snapshot first, so out of combat a body WITH a snapshot got
    /// `u32::MAX` while a vehicle/trader without one got the 6-hex debug fallback -- two rules where
    /// the original has one. [`GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES`] is now what it says it is: a
    /// fallback for "no real number can be had", reachable only in combat.
    #[must_use]
    pub(in crate::level::scene) fn overlay_anchor_budget_hexes(&self) -> u32 {
        if !self.combat_mode {
            return u32::MAX;
        }
        let Some(movement) = self.overlay_anchor_movement() else {
            return GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES;
        };
        movepoints::hex_budget(
            self.overlay_anchor_current_mp().unwrap_or(0),
            movement.mp_per_hex,
            movement.overloaded,
        )
    }

    /// The currently [`Self::selected`] body's hex, or `None` when nothing is selected (or the
    /// номер тела мог освободиться -- `disappear` его освобождает, и потому это остаётся
    /// поиском, а не предположением).
    #[must_use]
    pub(in crate::level::scene) fn selected_hex(&self) -> Option<usize> {
        self.selected
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.hex)
    }

    /// The hex [`Self::cursor_pick`] currently reports, or `None` when the cursor is not
    /// over a hex at all (hovering a body, hovering nothing, [`Self::tactical_cursor`] off with a
    /// stale/absent pick, or no pick has been computed yet) --
    /// [`crate::logic::pick::Pick::hex`]'s own "hex and entity are mutually exclusive outcomes"
    /// rule (that type's doc) means this is `None` even while hovering a real, on-screen body.
    ///
    /// This is a read of WHATEVER [`Self::cursor_pick`] currently holds, not a re-derivation from
    /// [`Self::tactical_cursor`]'s own state -- [`Self::debug_set_cursor_hex`] deliberately writes
    /// [`Self::cursor_pick`] directly, bypassing [`Self::update_cursor_pick`]'s screen-space
    /// unproject entirely (that method's own doc), so this CAN return `Some` even with
    /// [`Self::tactical_cursor`] `false` -- `examples/shoot.rs`'s `cursor=HEX` capture hook relies
    /// on exactly that to preview a route with no window, mouse, or tactical mode active at all.
    #[must_use]
    pub(in crate::level::scene) fn cursor_target_hex(&self) -> Option<usize> {
        self.cursor_pick.as_ref().and_then(Pick::hex)
    }

    /// The tactical hex overlay's four layers for THIS scene's current grid/squad/
    /// selection/cursor. `&mut self` (M5.3's original version took `&self`) because it now
    /// maintains [`Self::anchored_overlay`], the cache [`AnchoredOverlay`]'s own doc explains --
    /// still callable without going through [`Self::render`]/`KeyG` (a caller like
    /// `examples/shoot.rs`'s `grid` flag just needs a `mut` binding now instead of none at all).
    /// Returns silently (not an error) on every "nothing to show" case -- a level with no grid, or
    /// a grid with nobody on the squad's team placed -- since those are already reported once, at
    /// LOAD time, by the existing `no population: ...` diagnostics this method's own callers
    /// cannot usefully repeat on every call without spamming stderr once M5.4 calls the equivalent
    /// of this per cursor move.
    ///
    /// * `path`: **the route of the body that is WALKING** ([`Self::moving_route_hexes`]) --
    ///   `PathShowDrv`'s own layer and nothing else's. It lights when the order builds the activity
    ///   ([ДИЗ] `0x5C01F8` fills, `0x5C0208` switches on, both inside `PathShowDrv::ctor`
    ///   `0x5C0190`), loses a hex on every step taken ([ДИЗ] slot 2 `0x5C0300`: `0x5C032D` refills
    ///   the shortened vector, `0x5C033D` switches it on again) and goes dark when the walk ends
    ///   ([ДИЗ] dtor `0x5C0271`, slot 1 `0x5C0379`). ⛔ **Until 2026-08-15 this port drew the route
    ///   to the hex under the CURSOR here, which the engine never does at all**
    ///   (`docs/audit/recon-path-preview.md`: the class is constructed from exactly one place,
    ///   `sub_5AD870` under `test bl,0x10`, and that factory always ends in `MoveActivity::ctor` --
    ///   no mouse-move handler is anywhere in the chain). The hover preview survives as the port's
    ///   own debug option, [`Self::path_preview`], **off by default**; with it on, the pre-2026-08-15
    ///   behaviour is restored exactly (route to [`Self::cursor_target_hex`] when that hex is in
    ///   reach, otherwise the FARTHEST reachable hex on the grid, ties broken toward the lowest hex
    ///   index -- which is what `examples/shoot.rs`'s `grid` flag, driving no cursor at all, has
    ///   always shown), and a walk in progress still wins over it.
    /// * `front`/`joint`: [`AnchoredOverlay::front`]/[`AnchoredOverlay::joint`] verbatim -- see
    ///   that type's own doc for the disassembled `sub_5C1E80` -> `sub_55C270` -> `sub_55D3B0` ->
    ///   `sub_55A080` call chain backing `front`'s specific source, and for why both are cached by
    ///   anchor rather than recomputed on every call.
    /// * `land`: always empty -- landing/transport zones are out of scope for M5.3 (this module's
    ///   own doc).
    ///
    /// Both wave-search queries pass [`Self::occupancy_by_hex`] as `occupant` (task brief
    /// requirement 6) instead of M5.3's `|_| None` -- a placed body genuinely blocks the flood now,
    /// so `front`/`path` route around occupied hexes rather than through them.
    ///
    /// # When `front` is rebuilt -- and why NOT while a body is walking
    ///
    /// The move-range highlight is layer `1` of the original's own grid-overlay renderer
    /// (`sub_5478C0(1, …)`), and exactly two functions ever publish that layer:
    ///
    /// * `sub_527060(entity)` -- floods from `entity` (`sub_55C270(…, 0, 3)`) and republishes layer
    ///   `1` (the `push 1` at `0x5270ee`, read off the bytes -- Hex-Rays misattributes that push to
    ///   `sub_546870`, which takes no arguments at all; `crate::logic::path::PassField::border`'s
    ///   own doc has the artefact written out). Its callers are `sub_572720`/`sub_572760`
    ///   (selection) and `sub_5731D0`/`sub_573240`/`sub_5732F0`
    ///   (`Switch2Run`/`Switch2Sit`/`Switch2Stand`, which reprice the hex).
    /// * `sub_5C1E80` -- called from ONE place, `sub_5C27D0`, and only on the branch that has just
    ///   unlinked a FINISHED activity and found the activity list empty
    ///   (`if (**this == *this) sub_5C1E80();`).
    ///
    /// So the original rebuilds the highlight on selection, on a gait/stance change, and when the
    /// activity queue DRAINS -- i.e. once the walk is over, from the hex the body actually ended on.
    /// It does not rebuild it per hex entered: what shrinks visibly during a walk is layer `0`, the
    /// PATH line, which `PathShowDrv` (`sub_5C0300`) pops one point off per step. This port matches
    /// that: the cache is keyed on the anchor hex, and the three events above drop it explicitly
    /// (`Self::try_select` via the anchor changing, `Self::set_gait`,
    /// `Self::advance_active_movement` on arrival), plus one the original has no counterpart for --
    /// [`Self::refresh_combat_mode`] flipping, since this port's own out-of-combat range is
    /// unbounded. `tests/logic_movement.rs`'s
    /// `the_move_range_zone_is_not_rebuilt_while_the_body_is_still_walking` pins the "not per hex
    /// entered" half of this against a real map, and fails if the cache is treated as always stale.
    ///
    /// **Evidence level.** "Exactly two functions publish layer `1`" is MEASURED, not inferred: the
    /// slot is `sub_5478C0`'s own first stack argument, and all six of its call sites in the image
    /// were disassembled and read (`push <slot>` immediately before the `call sub_546870` whose
    /// return becomes `ecx`):
    ///
    /// ```text
    /// sub_5C0190  slot 0 (path)     sub_527060  slot 1 (FRONT)
    /// sub_5C0300  slot 0 (path)     sub_5C1E80  slot 1 (FRONT)
    /// sub_526E50  slot 2 (joint)    sub_526FB0  slot 3 (land)
    /// ```
    ///
    /// -- which also confirms `PathShowDrv` (`sub_5C0300`) touches layer `0` and never `1`, and
    /// independently corroborates `grid_pass`'s own `SLOT_PATH`/`SLOT_FRONT`/`SLOT_JOINT`/
    /// `SLOT_LAND` numbering. Everything else named here -- WHO calls `sub_527060`, `sub_5C27D0`'s
    /// drained-queue branch, what `PathShowDrv` pops per step -- is still **Hex-Rays only**.
    #[must_use]
    pub fn grid_overlay_layers(&mut self) -> GridOverlayLayers {
        let Some(grid) = self.grid.as_ref() else {
            return GridOverlayLayers::default();
        };
        // ⛔ `PLAN.md` F7: `path` and `front` are functions of the PLAYER's cursor and selection,
        // and the game form is not the current form during a computer turn -- `HMForm` is.
        // `HMForm::on_enter` (`sub_5502B0`) opens screen `8` through the opener that also takes
        // camera input away (`sub_522510(0)`), so the machinery those two layers ride is switched
        // off at the source. The 2026-08-13 play-test saw the consequence directly: once A5 let the
        // world show through during a watched enemy move, the player's route preview was still
        // chasing the mouse over it.
        //
        // ⚠️ `joint` is NOT gated with them, and that distinction is measured rather than assumed:
        // layer 2 is switched on at level entry (`sub_50E610`/`sub_50EC10`) and never switched off
        // by any of `sub_547BB0`'s ten call sites, so the exit zones stay lit through a computer
        // turn.
        if self.forms.current() != crate::logic::hidden_movement_screen::Form::Game {
            return GridOverlayLayers {
                joint: Self::joint_hexes(grid),
                ..GridOverlayLayers::default()
            };
        }
        // `PathShowDrv`'s layer, built BEFORE the anchor gate on purpose: in the original the
        // grey route belongs to the ACTIVITY, not to the selection ([ДИЗ] `docs/audit/
        // recon-path-preview.md` §3 -- the two layers that do hang off the selection are `front`
        // (`sub_527060`/`sub_52C620`) and `land` (`sub_526FB0`/`sub_52C600`), and only those two).
        // So a body that walks on with its selection dropped keeps its route lit, exactly as it
        // does there, instead of the route vanishing because this method returned early.
        let walking_path: Vec<[f32; 3]> = self
            .moving_route_hexes()
            .into_iter()
            .filter_map(|index| grid.hexes.get(index).map(|hex| hex.center))
            .collect();
        // (живой прогон 09.09 вечер-4: «вокруг машины с выделенным персонажем должен
        // быть круг активных точек, куда он может высадиться»): у ВЫДЕЛЕННОГО СИДЯЩЕГО нет
        // диапазона ходьбы — его «фронт» это круг клеток высадки вокруг НОСИТЕЛЯ
        // ([`crate::logic::carrier::drop_cells`], тот же список, что выбирает клетку клика
        // [`Self::alight_at_cursor`]). Волна от его собственной клетки не строится вовсе: клетка
        // сидящего — точка посадки, давно не его. Поведение оригинала для этого случая не
        // разведано — сделано по просьбе владельца, расхождение в KNOWN_DIVERGENCES.
        if let Some(selected) = self
            .selected
            .filter(|&index| self.carrier_of(index).is_some())
        {
            let Some(carrier) = self.carrier_of(selected) else {
                return GridOverlayLayers::default();
            };
            let Some(placement) = self.try_body(carrier) else {
                return GridOverlayLayers::default();
            };
            let occupied: Vec<bool> = self
                .occupancy_by_hex()
                .iter()
                .map(Option::is_some)
                .collect();
            let landing =
                carrier::drop_cells(grid, &occupied, placement.hex, placement.footprint_rings)
                    .into_iter()
                    .filter_map(|index| grid.hexes.get(index).map(|hex| hex.center))
                    .collect();
            // п.4 аудита 28.09 ≙ `sub_585D60` [ПСК 0x585D60, снято 28.09]: фронт-слой
            // (зелёная зона) оригинал рисует ТОЛЬКО в бою — `v3 = sub_5C3800();
            // if (v3 == 0 && слой включён) рисовать` (это СЛОТ на отрисовке, не на
            // содержимом, поэтому круг высадки KDR-144 гейтится тем же условием: у
            // оригинала вне боя слой погашен ЦЕЛИКОМ, какого бы содержимого он ни нёс).
            let front = if self.marks_wave_front && self.combat_mode {
                landing
            } else {
                Vec::new()
            };
            return GridOverlayLayers {
                path: if self.marks_path {
                    walking_path
                } else {
                    Vec::new()
                },
                front,
                joint: Self::joint_hexes(grid),
                land: Vec::new(),
            };
        }
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return GridOverlayLayers::default();
        };
        let Some(anchor_hex) = self.overlay_anchor_hex() else {
            return GridOverlayLayers {
                // Same `sub_522910` index-0 gate as the full path below.
                path: if self.marks_path {
                    walking_path
                } else {
                    Vec::new()
                },
                joint: Self::joint_hexes(grid),
                ..GridOverlayLayers::default()
            };
        };

        // The cache is stale when the anchor MOVED, and otherwise only when something explicitly
        // drops it -- see this method's own doc for the exact set of events the ORIGINAL rebuilds
        // the highlight on, and which `self.anchored_overlay = None` reproduces each. It is
        // deliberately NOT keyed on the live budget: an M5.7 revision was, which re-ran the whole
        // `PassField::compute` flood on every hex a body walked over AND drew each of those floods
        // from the body's STALE hex, since `placement.hex` is only written on arrival. Measured on
        // `radar`, one 643-tick walk with this method called per tick: 87.2 ms keyed on the budget
        // against 15.1 ms keyed on the anchor alone.
        let stale = match self.anchored_overlay.as_ref() {
            None => true,
            Some(cached) => cached.anchor != anchor_hex,
        };
        if stale {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, anchor_hex, occupant_lookup(&occupancy));
            // a: which body occupies the anchor hex, resolved ONCE here (reusing `occupancy`,
            // already built above for `occupant_lookup`) and cached on `AnchoredOverlay` -- both the
            // real `MP / mp_per_hex` budget below AND `Self::overlay_anchor_movement`'s fast path
            // (`AnchoredOverlay::anchor_index`'s own doc) read this SAME resolution, so a cache-miss
            // pays for exactly one `occupancy_by_hex` allocation, not two or three.
            let anchor_index = occupancy
                .get(anchor_hex)
                .copied()
                .flatten()
                .and_then(|index| usize::try_from(index).ok())
                // `R4a1`: границей номера была длина списка, а у списка с дырами её нет —
                // спрашивается наличие записи.
                .filter(|&number| self.try_body(number).is_some());
            self.anchored_overlay = Some(AnchoredOverlay {
                anchor: anchor_hex,
                field,
                front: Vec::new(),
                joint: Vec::new(),
                anchor_index,
            });
            // Read AFTER the (index-carrying) cache entry is in place, so the fast path answers it.
            let budget_hexes = self.overlay_anchor_budget_hexes();
            let front = self
                .anchored_overlay
                .as_ref()
                .map(|anchored| {
                    anchored
                        .field
                        .border(sealed, budget_hexes, occupant_lookup(&occupancy))
                })
                .unwrap_or_default()
                .into_iter()
                .map(|index| grid.hexes[index].center)
                .collect();
            let joint = Self::joint_hexes(grid);
            if let Some(anchored) = self.anchored_overlay.as_mut() {
                anchored.front = front;
                anchored.joint = joint;
            }
        }
        // `unwrap`-free by construction: the branch above just set it whenever it was missing or
        // stale, so this is always `Some` here.
        let Some(anchored) = self.anchored_overlay.as_ref() else {
            debug_assert!(false, "anchored_overlay must be Some right after being set");
            return GridOverlayLayers::default();
        };

        // A walk in progress owns layer 0 outright; the port's own hover preview only ever fills it
        // when there is no walk to show and the option asked for it ([`Self::path_preview`]).
        let path: Vec<[f32; 3]> = if !walking_path.is_empty() || !self.path_preview {
            walking_path
        } else {
            let cursor_target = self
                .cursor_target_hex()
                .filter(|&hex| anchored.field.distance(hex).is_some());
            let target = cursor_target.or_else(|| {
                // Only walked when the cursor did not already answer the question -- see this
                // method's own doc on why an earlier revision paid for this unconditionally.
                (0..grid.hexes.len())
                    .filter_map(|index| {
                        anchored
                            .field
                            .distance(index)
                            .map(|distance| (distance, index))
                    })
                    .max_by_key(|&(distance, index)| (distance, Reverse(index)))
                    .map(|(_, index)| index)
            });
            target
                .and_then(|target| anchored.field.path_to(sealed, target))
                .unwrap_or_default()
                .into_iter()
                .map(|index| grid.hexes[index].center)
                .collect()
        };

        // `PLAN.md` F8 ≙ `sub_522910` indices 0 and 1: the only two layers the config can silence.
        // `joint` (index 2) and `land` (index 3) are forced on before the config is read at all.
        //
        // п.4 аудита 28.09 ≙ `sub_585D60` [ПСК 0x585D60, снято 28.09]: фронт-слой (зелёная
        // зона досягаемости) оригинал рисует ТОЛЬКО в бою — четвёртая, последняя отрисовка
        // стоит за `v3 = sub_5C3800(); if (v3 == 0 && *(this+2028) != 0)`, то есть
        // «в бою И слой включён». `sub_5C3800() != 0` = ВНЕ боя (`cmp byte [ecx+0x10], al;
        // sete al`, см. поле [`Self::combat_mode`]) — прежняя подпись «порт рисует front
        // всегда» именно здесь и расходилась с оригиналом (флаг считался непрочитанным,
        // а он прочитан). Гейт на содержимом, а не в пассе: [`GridPass`] остаётся
        // чистым растеризатором, вызывающий просто не handing ему гексы — тот же шов,
        // которым `sub_547BB0` гасит слой у оригинала.
        GridOverlayLayers {
            path: if self.marks_path { path } else { Vec::new() },
            front: if self.marks_wave_front && self.combat_mode {
                anchored.front.clone()
            } else {
                Vec::new()
            },
            joint: anchored.joint.clone(),
            land: Vec::new(),
        }
    }

    /// a: the movement-point PRICE (or shortfall) of the route [`Self::grid_overlay_layers`]'s
    /// `path` layer currently previews -- `logic::movepoints::route_cost`, priced against
    /// [`Self::overlay_anchor_movement`]'s own `mp_per_hex`/`turn_start_mp`/`overloaded` snapshot
    /// and the CACHED [`PassField`]'s hop count to [`Self::cursor_target_hex`] (the same field
    /// [`Self::grid_overlay_layers`] itself descends for `path` -- this does not recompute it).
    ///
    /// `current_mp` is the anchor's LIVE balance
    /// ([`PopulationPlacement::current_mp`]), not its turn-start snapshot -- the red SHORTFALL the
    /// player sees (`sub_572470`'s own negative number) has to grow as the body spends its points,
    /// or a route the body can no longer afford still prices as affordable.
    ///
    /// `None` when there is no overlay anchor at all, the anchor body has no movement snapshot
    /// (`Self::overlay_anchor_movement`'s own doc), [`Self::grid_overlay_layers`] has not been
    /// called yet this anchor (no [`Self::anchored_overlay`] to read a hop count off), or the
    /// cursor is not currently over a hex this field can reach at all.
    ///
    /// MP accounting is [`Self::combat_mode`] -- out of combat `sub_572470` shows the full price and
    /// never computes a shortfall at all (that field's own doc).
    #[must_use]
    pub fn cursor_route_cost(&self) -> Option<i32> {
        let current_mp = self.overlay_anchor_current_mp().unwrap_or(0);
        let movement = self.overlay_anchor_movement()?;
        let anchored = self.anchored_overlay.as_ref()?;
        let target = self
            .cursor_target_hex()
            .filter(|&hex| anchored.field.distance(hex).is_some())?;
        let hexes = anchored.field.distance(target)?;
        Some(movepoints::route_cost(
            hexes,
            movement.mp_per_hex,
            current_mp,
            self.combat_mode,
            movement.overloaded,
        ))
    }
}

/// What [`GameScene::grid_overlay`]'s cache is keyed by -- recomputing
/// [`GameScene::grid_overlay_layers`] (a wave flood over the whole grid) is only necessary when
/// one of these inputs actually changes, not on every render call while the overlay is visible.
/// Deliberately a named struct with room to grow rather than a bare `Option<usize>`: M5.4 added a
/// cursor-driven route target this way.
///
/// **Still no `limit` field, even though MP became a live balance in M5.7.** An earlier revision of
/// this doc justified the omission with "`MP` is not yet a LIVE, spendable balance in this port",
/// which stopped being true the moment [`PopulationPlacement::current_mp`] started being deducted
/// and repriced. The budget is now a live number that the anchor alone does NOT
/// determine, and keying this struct on it was measured to be the wrong fix: the flood is `O(grid)`
/// and re-running it whenever the balance ticks cost 87.2 ms against 15.1 ms on `radar`. Every
/// producer of a budget change therefore drops the cache EXPLICITLY instead --
/// [`GameScene::invalidate_move_range`] from [`GameScene::set_gait`]/[`GameScene::set_stance`], and
/// the matching pair of lines on the walk/turn-boundary paths. Adding a `limit` field here would
/// re-introduce that cost, not fix a staleness bug; the invariant to keep is "every write to a
/// balance or a per-hex price is followed by an explicit drop", which
/// `tests/logic_stance.rs::crouching_shrinks_the_highlighted_move_range` pins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) struct GridOverlayKey {
    /// [`GameScene::overlay_anchor_hex`] at the time [`GameScene::grid_overlay`] was last
    /// computed -- M5.4's selected body when one exists, [`GameScene::squad_anchor_hex`]
    /// otherwise (that method's own doc).
    pub(in crate::level::scene) anchor: Option<usize>,
    /// [`GameScene::cursor_target_hex`] at the time [`GameScene::grid_overlay`] was last
    /// computed -- the hex the port's own hover preview ([`GameScene::path_preview`]) routes TO.
    /// `None` whenever the cursor is not over a hex at all (hovering a body, hovering nothing, or
    /// `Self::tactical_cursor` off), in which case that preview falls back to its
    /// farthest-reachable-hex form. Kept in the key even with the preview off (its default): the
    /// field costs one `Option<usize>` comparison a frame, and dropping it would mean the key's
    /// shape changed with a debug option, which is exactly the kind of conditional caching that
    /// hides staleness.
    pub(in crate::level::scene) cursor: Option<usize>,
    /// The walking body and how many hexes of its route it has already crossed --
    /// `(index, hexes_traveled)`, `None` when nobody is walking.
    ///
    /// This is what makes layer 0 SHORTEN on screen: the original refills it once per step (slot 2,
    /// [ДИЗ] `0x5C032D`/`0x5C033D`), and a key without this field would compute the whole route once
    /// at the order and then never look at it again, leaving the grey hexes lit under the body all
    /// the way to the end of the walk.
    pub(in crate::level::scene) walk: Option<(usize, u32)>,
}

/// The part of [`GameScene::grid_overlay_layers`]'s work that depends ONLY on
/// [`GameScene::overlay_anchor_hex`] (and the grid/occupancy), cached separately from `path` --
/// the M5.4 review's own finding: hovering a NEW hex under the cursor changes only `path`, but
/// without this split every mouse move recomputed `CrossingPoints::from_grid` (a full pass over
/// the grid), [`GameScene::occupancy_by_hex`] (an allocation sized to the grid), and a whole
/// [`PassField::compute`] flood plus [`PassField::border`] pass -- several full grid passes a
/// second while the mouse was simply being dragged across a level. [`GameScene::anchored_overlay`]
/// holds the last one of these built; a cache miss (the anchor itself changed -- a different body
/// got selected, or the squad anchor moved) is the only thing that rebuilds it. `path` itself is
/// cheap by comparison (`PassField::path_to`'s own doc: `O(route length)`, a descent over an
/// ALREADY-FILLED field) and is recomputed on every call regardless, straight off `self.field`.
pub(in crate::level::scene) struct AnchoredOverlay {
    /// The [`GameScene::overlay_anchor_hex`] this was built for -- a mismatch is this cache's own
    /// invalidation signal, mirroring [`GridOverlayKey::anchor`] but WITHOUT `cursor` (that is
    /// exactly the field this split exists to stop invalidating this half of the cache).
    pub(in crate::level::scene) anchor: usize,
    /// The finished wave flood -- kept around (not just its `front`/`path` OUTPUTS) so
    /// [`PassField::path_to`] can descend it fresh on every call without re-running
    /// [`PassField::compute`].
    pub(in crate::level::scene) field: PassField,
    pub(in crate::level::scene) front: Vec<[f32; 3]>,
    /// Every crossing-point hex on this level -- grid-only, but recomputed alongside `front` rather
    /// than given its own cache key, since nothing on a loaded level ever changes what
    /// [`CrossingPoints::from_grid`] returns; keying it by [`Self::anchor`] anyway costs nothing
    /// (it is naturally invalidated no more often than `front` already is) and avoids a THIRD cache
    /// shape for a value this cheap to keep alongside these two.
    pub(in crate::level::scene) joint: Vec<[f32; 3]>,
    /// a: which body occupies [`Self::anchor`], resolved
    /// ONCE alongside `front`/`joint` (reusing the SAME `occupancy` that cache-miss branch already
    /// built for `occupant_lookup`) so [`GameScene::overlay_anchor_movement`] -- and therefore
    /// [`GameScene::cursor_route_cost`], the hot path a per-frame HUD would exercise -- does not
    /// pay for a fresh [`GameScene::occupancy_by_hex`] allocation on every call. A review found the
    /// pre-cache version doing exactly that: an allocation sized to the whole grid on every single
    /// `cursor_route_cost` call, right next to a `grid_overlay_layers` that had already gone out of
    /// its way to avoid the equivalent double-allocation for `front` itself.
    ///
    /// Keeps the INDEX rather than a clone of the body's `movement` snapshot: MP is a live
    /// balance now ([`PopulationPlacement::current_mp`]), and a clone taken at cache-fill time would
    /// be exactly the stale-snapshot bug this milestone exists to remove. Reading through the index
    /// costs one bounds-checked `Vec` index and can never disagree with the body itself.
    pub(in crate::level::scene) anchor_index: Option<usize>,
}

/// A fixed FALLBACK move budget for the debug `front_grid`/`path_grid` layers, in hexes --
/// used only when there is no real [`crate::logic::movepoints::CharacterMovement`] to compute one
/// from (`Self::overlay_anchor_movement`'s own doc: no `unit_inv.txt`, or an anchor that is not a
/// `people.txt` body). M5.5a replaced the UNCONDITIONAL use this constant used to get with the real
/// `MP / mp_per_hex` budget (`crate::logic::movepoints::hex_budget`) whenever the anchor body's
/// movement snapshot is available -- see [`GameScene::grid_overlay_layers`]'s own call site. Chosen
/// purely to make `front_grid` visible on a typical level without covering the whole map when the
/// real number cannot be had -- not a measured value.
pub(in crate::level::scene) const GRID_OVERLAY_DEBUG_MOVE_LIMIT_HEXES: u32 = 6;
