//! Тактика: выбор бойца, кольца выбора.

use crate::level::scene::*;

impl GameScene {
    /// The currently selected body, as an entity number — for
    /// a test/capture that wants to assert or drive selection without going through
    /// [`Self::on_event`]. See [`Self::debug_select`] to set it the same way, and
    /// [`Self::debug_select_by_hex`] for a capture-friendly "select whoever stands on this hex"
    /// convenience `examples/shoot.rs` uses.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// M8 (A) ≙ the `eyes` button, `sub_56DEE0` case 4 → `sub_56FF10`: the view-from-a-soldier
    /// toggle.
    ///
    /// The original's own two arms, in its own order:
    ///
    /// * already in mode `2` (`*(*(cam+76) - 4) == 2`) → `sub_4942B0(cam)`, which flies the free
    ///   camera back over [`Camera::PERSON_CAMERA_EXIT_SECONDS`];
    /// * otherwise → walk the entity registry for the FIRST selected body and hand it to
    ///   `sub_493980(cam, id)` → `sub_4B7FE0`, which builds the strategy on that body's bone.
    ///
    /// This port has one selection rather than a registry walk, so "the first selected" is
    /// [`Self::selected`]. Everything else is the original's: no selection, no mode change; no
    /// `view_bone`, no mode change either — `sub_4B7C10`'s own gate.
    ///
    /// Where the free camera returns TO is this port's choice and is recorded as such: the original
    /// keeps the pre-mode pose inside the strategy it destroys, which this port has no object to
    /// hold, so it flies back to the pose the camera had when the mode was entered.
    /// **`R7`: кого показывает вид из глаз — ПЕРВОЕ ВЫДЕЛЕННОЕ тело стороны `4`**, найденное
    /// обходом реестра, а не поле «что сейчас выделено».
    ///
    /// `[ДИЗ 0x40344D..0x4034AA]`, хвост кадра камеры `sub_402CF0`:
    ///
    /// ```text
    /// 0x40344d  push 0x3b0000 / push 4 / push 0x700   ; ТОЛЬКО сторона игрока, все три вида
    /// 0x403483  call 0x538050                         ; контекст записи
    /// 0x40348a  call 0x633800                         ; байт контекста +0x30 -- выделение
    /// 0x403491  jne 0x40349d                          ; ненулевой -> взять эту и ОБОРВАТЬ обход
    /// 0x4034a2  call 0x59c750                         ; её номер
    /// 0x4034aa  call 0x493980                         ; и переключить камеру на неё
    /// ```
    ///
    /// Байт `+0x30` контекста — выделение: единственный писатель `sub_51F950`
    /// (`ActiveContext::SetActive`, `[ДИЗ 0x51F956]`), который при СМЕНЕ значения шлёт по шине
    /// сущности код `0xB`. ⚠️ Сама `sub_633800` — четыре байта (`return *(this+48)`), и
    /// COMDAT-folding слил её с геттерами чужих классов: её список вызывающих о принадлежности не
    /// говорит ничего, смысл взят у писателя.
    ///
    /// # Чем это отличается от `self.selected`
    ///
    /// У движка выделение — флаг НА КАЖДОМ теле, и обход берёт первое по номеру слота; у порта
    /// выделено одно тело сразу. Совпадает это не всегда: выделить можно и тело не из отряда
    /// (`Self::select_body` пускает любое), а обход оригинала такое просто не выдаст — маска
    /// `4` его отсекает. Тогда оригинал берёт первого выделенного бойца ОТРЯДА, а порт до этой
    /// правки лез в глаза кому попало.
    #[must_use]
    pub(in crate::level::scene) fn first_selected_squad_body(&self) -> Option<usize> {
        let selected = self.selected?;
        self.entities
            .walk(
                registry::ANY_KIND,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .map(|(number, _)| number)
            // Обход ОБРЫВАЕТСЯ на первом подходящем -- это не «собрать всех».
            .find(|&number| number == selected)
    }

    /// The ONE gate every path into [`Self::select`] goes through --
    /// [`Self::handle_tactical_click`]'s `Select`/`Use` arms and [`Self::debug_select`] both call
    /// this instead of each re-checking [`crate::logic::squad::can_select`] by hand (an earlier
    /// revision duplicated that check at both call sites, which is exactly the kind of "two places
    /// agree by convention, not by construction" gap this crate's own doc conventions warn about
    /// elsewhere). Returns whether the selection happened; refuses (and reports why, throttled --
    /// [`Self::refused_selection_diagnostics`]'s own doc) when `index` is out of range or the gate
    /// refuses the body that owns it.
    pub(in crate::level::scene) fn try_select(&mut self, index: usize) -> bool {
        // Имя и команда снимаются копией: ниже пишется свой же список пожаловавшихся, а он живёт
        // в той же сцене, что и тело.
        let Some((sys_name, team)) = self
            .try_body(index)
            .map(|placement| (placement.sys_name.clone(), placement.team.clone()))
        else {
            return false;
        };
        // A corpse is not a soldier. Until this gate existed, a body whose HP had reached
        // zero stayed selectable, kept its move points refilled every turn and could fire -- a live
        // run had a DEAD player kill an enemy on the turn after his own death.
        if self.is_gone(index) {
            if self.refused_selection_diagnostics.insert(index) {
                eprintln!(
                    "kdr level {}: cannot select body #{index} sys_name={sys_name:?}: it is dead",
                    self.level_name
                );
            }
            return false;
        }
        // Сторона — из СЛОВА записи, не из строки расстановки. Носитель при
        // посадке принимает сторону пассажира именно СЛОВОМ (`sub_515A30`/`sub_518F80` правят
        // слово и больше ничего — док [`Self::board_carrier`]), и выделение обязано её видеть:
        // машина со строкой `enemy`, в которую сел боец отряда, выделяется кликом как своя.
        // Строка `team` остаётся вторым хозяином для читателей, ещё не переведённых на маску.
        let word_team = self
            .entities
            .entry(index)
            .map_or(0u8, |entry| entry.word().team());
        if !squad::can_select_byte(word_team, self.possess_any) {
            if self.refused_selection_diagnostics.insert(index) {
                eprintln!(
                    "kdr level {}: cannot select body #{index} sys_name={sys_name:?} (team \
                     {team:?}); pass -possess-any or press KeyP to enable the M5.4 debug \
                     possession mode",
                    self.level_name
                );
            }
            return false;
        }
        self.select(index);
        true
    }

    /// The single selection setter -- the port's equivalent of `sub_56B0E0`, which the task
    /// brief's own recon establishes is TEAM-AGNOSTIC (does the same work for any body regardless
    /// of team). [`Self::try_select`] is what actually gates on team
    /// ([`crate::logic::squad::can_select`]), matching that same brief's "possession is exactly
    /// removing the two CALL-SITE checks, not a new mechanic in the setter" conclusion -- so this
    /// method itself never checks `possess_any` at all, and is private (only [`Self::try_select`]
    /// and [`Self::cycle_squad_selection`]/[`Self::select_squad_slot`] -- both of which only ever
    /// name an ALREADY-team-`player` body, module doc -- call it directly).
    ///
    /// Also prints the diagnostic line the 2026-08-01 overlapping-characters investigation's own
    /// closing checklist asked for (`sys_name`, `record`, hex index, world position, distance to
    /// the nearest OTHER body) -- to stderr, not an on-screen overlay: this scene has no text
    /// compositing path for a direct-`wgpu` [`GpuScene`] at all (unlike the Canvas-based
    /// [`DiagnosticScene`] below, which draws through a completely different, CPU-raster code
    /// path), and building one only for this one diagnostic was judged out of scope for M5.4 --
    /// see the task report's own "Решения" section for the full reasoning. Gated by
    /// [`Self::selection_diagnostics`] (`true` by default) rather than unconditional: a
    /// `Tab`/`Shift+N` cycle through a squad, or a capture that selects many bodies in a loop,
    /// would otherwise spam one line per selection during perfectly ordinary play, not just the
    /// deliberate investigation this line exists for.
    ///
    /// A additionally appends this body's OWN [`PopulationPlacement::movement`] snapshot
    /// (`mp_per_hex`/`turn_start_mp`/carried weight/overload) to the same line, per the task
    /// brief's "вывести в ту же диагностику, что уже печатает выделение" instruction. The route
    /// COST to whatever the cursor currently targets is deliberately NOT included here: selecting a
    /// body only moves [`Self::overlay_anchor_hex`] as of THIS call, and [`Self::anchored_overlay`]
    /// is only refreshed by the NEXT [`Self::grid_overlay_layers`] call (typically the following
    /// `render`) -- printing [`Self::cursor_route_cost`] from inside `select` itself would read the
    /// STALE, previous anchor's cached field almost every time. [`Self::cursor_route_cost`] stays
    /// its own public method precisely so a caller that already knows it ran `grid_overlay_layers`
    /// this frame (a future HUD, M5.5b) can read a fresh number instead.
    ///
    /// Additionally appends WHO this body currently sees ([`Self::visible_bodies`],
    /// `crate::logic::vision`) to the same line -- the task's own "минимально: сообщать, кого видит
    /// выделенное тело" requirement, wired the same way M5.5a's `movement=[...]` field already was:
    /// onto the one diagnostic line this scene has, not a new on-screen HUD (this direct-`wgpu`
    /// scene still has no text compositing path at all -- see this method's own doc above).
    pub(in crate::level::scene) fn select(&mut self, index: usize) {
        self.selected = Some(index);
        if !self.selection_diagnostics {
            return;
        }
        let Some(placement) = self.try_body(index) else {
            return;
        };
        let neighbor = self
            .nearest_neighbor_distance(index)
            .map_or_else(|| "n/a".to_owned(), |distance| format!("{distance:.3}"));
        let movement = placement.movement.as_ref().map_or_else(
            || "n/a".to_owned(),
            |movement| {
                format!(
                    // `mp` is the LIVE balance (`PopulationPlacement::current_mp`), printed
                    // FIRST and next to the fresh-turn number it is spent down from -- reading only
                    // `turn_start_mp` here would report a body that has already walked as still
                    // holding a full turn's worth.
                    // Appends the live gait and whether this body may run at all -- the two
                    // fields `KeyB` writes, so a play-tester can tell "the key did nothing" from
                    // "the veto refused it" without reading the key handler's own line. M5.9 adds
                    // the live stance and whether the body may crouch, for the same reason and for
                    // `KeyC`.
                    "mp={} of turn_start_mp={} mp_per_hex={} weight={:.1}/{:.1} overloaded={} \
                     gait={:?} can_run={} stance={:?} can_crouch={}",
                    placement
                        .current_mp
                        .map_or_else(|| "n/a".to_owned(), |mp| mp.to_string()),
                    movement.turn_start_mp,
                    movement.mp_per_hex,
                    movement.carried_weight,
                    movement.max_weight,
                    movement.overloaded,
                    placement.gait,
                    placement.can_run,
                    placement.stance,
                    placement.can_crouch()
                )
            },
        );
        let sees = self.visible_bodies(index).map_or_else(
            || "n/a".to_owned(),
            |bodies| {
                if bodies.is_empty() {
                    "none".to_owned()
                } else {
                    bodies
                        .iter()
                        .filter_map(|&other| self.try_body(other))
                        .map(|other| format!("{:?}", other.sys_name))
                        .collect::<Vec<_>>()
                        .join(",")
                }
            },
        );
        eprintln!(
            "kdr level {}: selected body #{index} sys_name={:?} record={} team={:?} hex={} \
             pos=({:.3}, {:.3}, {:.3}) nearest_neighbor={neighbor} movement=[{movement}] sees=[{sees}]",
            self.level_name,
            placement.sys_name,
            placement.record,
            placement.team,
            placement.hex,
            placement.position[0],
            placement.position[1],
            placement.position[2],
        );
    }

    pub(in crate::level::scene) fn selection_ring_sprites(
        &self,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        let Some(selected) = self.selected else {
            return Vec::new();
        };
        // (глазной прогон 09.09, пункт 1: «кружочки остаются рядом с трамваем»):
        // кольцо сидящего рисуется НЕ на его собственной клетке. У оригинала кольцо — реакция
        // ГРАФА на выделение (`byte [ctx+0x30]` → граф vft[1] case 11 → слот 9 графа:
        // GraphHuman `sub_548020` / GraphVehicle `sub_548410` → `sub_547D10(this,3, активен?
        // 1:2)` → слот 24 `sub_449A90` SetEffect, разведка
        // `docs/audit/2026-09-09-kdr144-crew-of-vanishing-carrier.md` §3), а у скрытой фигуры
        // эффекты сняты циклом `sub_4444A0` — поэтому у посаженного своего кольца НЕТ, зато
        // `Selector` (`sub_572F80`-хвост) активирует и НОСИТЕЛЬ, и `sub_548410` рисует кольцо
        // вокруг МАШИНЫ. Здесь то же: центр кольца — носитель выделенного сидящего.
        let ring_owner = self.carrier_of(selected).unwrap_or(selected);
        // **L4** (живой прогон 2026-08-19, находка 6): «где тело ПРЯМО СЕЙЧАС», а не «где стоит
        // его размещение». Идущее тело живёт на [`ActiveMovement::body`], а
        // [`PopulationPlacement::position`] дописывается только по концу ходьбы
        // ([`Self::advance_active_movement`]) — кольцо оставалось на клетке, с которой боец ушёл, и
        // прыгало к нему в конце. У оригинала такого разделения нет вовсе: сущность И ЕСТЬ ходок
        // ([`Self::entity_position`]'s own doc), поэтому спрашивать надо
        // [`Self::entity_world_position`], как это уже делает камера.
        let Some(origin) = self.entity_world_position(ring_owner) else {
            return Vec::new();
        };
        // (живой прогон 09.09 вечер-4: «кружочки вокруг машины не появляются»):
        // `SetEffect` (слот 24, `sub_449A90`) меряет кольцо по САМОЙ сущности —
        // `max(0.5, 0.4·габарит)`, а не по строке таблицы (там `Radius=0.5` — человеческий
        // минимум). Кольцо табличного радиуса у `large`/`huge`-корпуса пряталось ВНУТРИ машины и
        // было невидимо. Габарит порта — диаметр footprint'а в гексах (`2·rings+1`, гекс = 1.0):
        // пешеход 1 → 0.5 (пол!), `small`-техника 3 → 1.2, `large`/`huge` 5 → 2.0.
        let extent = self
            .try_body(ring_owner)
            .map_or(1.0, |placement| (2 * placement.footprint_rings + 1) as f32);
        let ring_radius = (0.4 * extent).max(0.5);
        self.effect_table
            .effects(effects::SMALL_SELECTION)
            .iter()
            .filter_map(|def| {
                let mut system = crate::level::particles::ParticleSystem::from_def(
                    def,
                    origin,
                    [0.0; 3],
                    // Density deliberately `1.0`: the ring is an interface marker, and the
                    // effects-quality slider must not thin it out. See `from_def`'s own arm.
                    1.0,
                    0,
                    self.clock_seconds,
                )?;
                if let crate::level::particles::ParticleSystem::Selection(ring) = &mut system {
                    ring.set_radius(ring_radius);
                }
                Some((def.material.clone(), system.sprites(self.clock_seconds)))
            })
            .filter(|(_, sprites)| !sprites.is_empty())
            .collect()
    }

    /// Clears [`Self::selected`], if anything was selected -- `Self::on_event`'s `Escape` handler
    /// is the only caller today. NOT called from a click on the selection itself
    /// ([`CursorManager::Null`]'s arm in [`Self::handle_tactical_click`] is deliberately empty, not
    /// a `self.deselect()`) -- the task brief describes only "target == selected -> idx 0 (Null)",
    /// a no-op cursor manager, with no click-to-deselect behaviour documented anywhere in the
    /// original's own chain; an earlier revision of this doc comment claimed `Null` used this
    /// method too, which was never true of the code.
    pub(in crate::level::scene) fn deselect(&mut self) {
        if self.selected.take().is_some() {
            eprintln!("kdr level {}: selection cleared", self.level_name);
        }
    }

    /// `Shift+1..8`: selects squad slot `slot` (1-based) -- [`Self::squad_member_index`]'s own
    /// doc explains what "slot" means here. Pressing the SAME slot a second time in a row (the
    /// task brief's own requirement) centers the camera on it instead of re-selecting it, matching
    /// the original's "цифры 1..8 — i-й слот отряда, причём повторное нажатие по уже выделенному
    /// центрирует камеру".
    pub(in crate::level::scene) fn select_squad_slot(&mut self, slot: usize) {
        let Some(index) = self.squad_member_index(slot) else {
            eprintln!("kdr level {}: squad slot {slot} is empty", self.level_name);
            return;
        };
        if self.selected == Some(index) {
            if let Some(placement) = self.try_body(index) {
                self.center_camera_on_body(placement.position);
            }
        } else {
            self.select(index);
        }
    }

    /// `Tab`: selects the NEXT of the six squad slots after [`Self::selected`], wrapping around --
    /// the task brief's own "Tab — следующий по шести слотам". Selects the first slot outright
    /// when nothing is selected yet, or the current selection is not a squad member at all (a
    /// possessed non-player body, in `possess_any` mode) -- `Tab` always lands ON a squad member
    /// rather than refusing to act just because the CURRENT selection is not one.
    /// `forward` — D21/P5: у кнопок `prev_hero`/`next_hero` листа персонажа два направления
    /// (`58A330`), у `N` — одно, поэтому направление стало параметром.
    pub(in crate::level::scene) fn cycle_squad_selection(&mut self, forward: bool) {
        let members: Vec<usize> = self
            .bodies()
            .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
            .map(|(index, _)| index)
            .collect();
        let Some(&first) = members.first() else {
            return;
        };
        let len = members.len();
        let next = self
            .selected
            .and_then(|current| members.iter().position(|&member| member == current))
            .map_or(first, |position| {
                members[if forward {
                    (position + 1) % len
                } else {
                    (position + len - 1) % len
                }]
            });
        self.select(next);
    }
}
