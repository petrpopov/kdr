//! Тактика: ход бойца вдоль маршрута, реакции на врага, остановки.

use crate::level::scene::*;

/// [`GameScene::active_movements`]'s payload: which placement is walking, and its live
/// [`crate::logic::movement::MovingBody`] state.
///
/// п.2-бис: очередь `pending_script_moves` из п.2 УДАЛЕНА — её работу выполняет сама
/// пер-тельность слота: скриптовые ходьбы двух тел идут параллельно, как у оригинала
/// (`MultiMoveActivity`/`|`-композиция), и ждать освобождения «единственного слота» больше
/// нечему. Повторный заказ ТОМУ ЖЕ телу заменяет его живую ходьбу — семантика
/// `sub_449ED0`/`sub_448EA0`, разбор в [`GameScene::start_move_along`].
pub(in crate::level::scene) struct ActiveMovement {
    /// Index into [`GameScene::bodies`] -- the SAME identifier
    /// [`GameScene::occupancy_by_hex`]'s own `occupant` closure uses (that method's own doc).
    pub(in crate::level::scene) index: usize,
    pub(in crate::level::scene) body: movement::MovingBody,
    /// Whether a camera focus was built for this walk -- `CameramanImp`'s slot 3
    /// (`sub_52AB50`, recon note) returning an object rather than `nullptr`.
    ///
    /// It changes NOTHING about the walk itself, and that is the point: the original's mask decides
    /// whether the camera is pointed at a move, never whether the move is played.
    ///
    /// Блок E: the object slot 3 returns is an [`EntityTake`], and as of 2026-08-13 this port
    /// builds one too ([`GameScene::look_at_shown_activity`]) and rides the walking body with it
    /// ([`GameScene::advance_camera_take`]). Until then the flag only reached the turn log.
    pub(in crate::level::scene) camera_follows: bool,
    /// Whether this walk carries a `PathShowDrv` — i.e. whether the order's own flag word had
    /// [`crate::logic::activity::DRV_PATH_SHOW`] ([ДИЗ] `test bl,0x10` @ `0x5AD99C`).
    ///
    /// `true` only for the PLAYER's own orders ([`crate::logic::activity::MASK_MOVE_PLAYER`]); every
    /// AI word the recon read lacks the bit, so an enemy crossing the map does not light the grey
    /// route on the player's screen. It is a per-walk fact, not a scene setting, because in the
    /// original it is an argument of the factory call and nothing else.
    pub(in crate::level::scene) path_shown: bool,
    /// Whether this walk can be interrupted at all by a newly seen hostile — the
    /// order's own flag word carried `crate::logic::activity::DRV_SPOT_INTERRUPT`
    /// (`OpponentViewDrv` `0x100` + `ReactionDrv` `0x200`). Both drivers sit in EVERY walking
    /// word except the scripted `0x80020`, whose walks a cutscene must play to the end.
    pub(in crate::level::scene) interruptible: bool,
    /// Whether the spotted-enemy MESSAGE is posted when the walk interrupts — the
    /// word carried `crate::logic::activity::DRV_SPOT_MESSAGE` (`0x8000`; the player's word
    /// only). [ДИЗ `sub_5C0FF0`: режим 2 → сообщение `enemy_spotted`].
    pub(in crate::level::scene) spot_message: bool,
    /// The hostiles already in sight when the walk STARTED — the analogue of both
    /// drivers' "already known" set (`ReactionDrv`'s ctor pre-fills one from the marker
    /// registry `sub_554EF0`; `OpponentViewDrv`'s set starts empty, and a walk never survives
    /// its own first refusal, so the knowns never grow during one). A hostile in here does not
    /// trigger the per-hex gate; one OUTSIDE it does.
    ///
    /// For a squad walker this is sight-now ∪ [`GameScene::ever_seen_hostiles`]
    /// — the original's prefill reads the walker's row of the SAME matrix whose keys are
    /// the ever-spotted enemies ([ДИЗ `sub_5BFA80`]), so «new» means «never seen this
    /// level», not merely «not in this walk's opening sight».
    pub(in crate::level::scene) known_hostiles: std::collections::HashSet<usize>,
    /// How many hexes the per-hex gate has already been asked at — the original asks
    /// the chain's slot 2 once per ENTERED hex (`sub_5BBA40`'s own order: bill, then ask), not
    /// every frame, and so does this.
    pub(in crate::level::scene) gated_hexes: u32,
    /// Whether this walk carries the «разрешение урона опасной зоны» — the order's
    /// own flag word had [`crate::logic::activity::DRV_ZONE_DAMAGE`] ([ДИЗ] `test bl, 0x20` @
    /// `0x5AD95D` → `PassDrv` mode 6 → бит 4 флаг-слова, при котором тик `sub_5BF2B0` наносит
    /// урон). Every walking word carries the bit; the field exists so the behaviour follows the
    /// word, not a constant.
    pub(in crate::level::scene) zone_damage: bool,
    /// How many hexes the FIRE gate has already billed — the flame damage is due
    /// once per ENTERED hex (`sub_5BF2B0`'s own «на каждом шаге»), and it must not ride the
    /// interrupt gate's counter above: a SCRIPTED walk ([`activity::MASK_MOVE_SCRIPT`]) is not
    /// interruptible, its [`Self::gated_hexes`] never moves, and the frame-rate-granular crush
    /// check would turn fire steps into fire FRAMES.
    pub(in crate::level::scene) fire_billed_hexes: u32,
    /// Создаётся ли для этой ходьбы `DecAccuracyDrv` —
    /// три условия фабрики `sub_5AD870` разом: бит слова
    /// [`activity::DRV_ACCURACY_FALL`] (только игрок), ЧЕЛОВЕК и режим бега
    /// (`GraphHuman+44 == 1` — [`crate::logic::movepoints::Gait::Run`] на момент
    /// построения активности, как его и читает фабрика). Счётчик слота 2 (`sub_5C0700`)
    /// отдельным полем не хранится: он тикает один раз за Вошедший гекс и читается один
    /// раз слотом 1 на завершении — его значение в этот момент и есть
    /// [`crate::logic::movement::MovingBody::hexes_traveled`].
    pub(in crate::level::scene) run_accuracy: bool,
    /// п.2-бис: слово заказа ЦЕЛИКОМ — нужно пер-тельному слоту, чтобы различать
    /// принуждённую (скриптовую) ходьбу от обычной при ЗАМЕНЕ: лэтч `RealEntity+596`
    /// оригинала ([ДИЗ `sub_449ED0`/`sub_448EA0`]) держится ровно битом
    /// [`crate::logic::activity::DRV_FORCED_MOVER`] этого слова (см. [`Self::start_move_along`]).
    pub(in crate::level::scene) mask: u32,
}

/// Открытая очередь реакционного выстрела `ReactionDrv`
/// (`sub_5BFA80`/`sub_5BFE50`), пережившая собственно ходьбу.
///
/// В оригинале драйвер живёт В ЦЕПОЧКЕ декораторов активности движения (бит `0x200`
/// слова заказа, [ДИЗ `sub_5AD870`]: `operator new(0x34)` + `call 0x5BFA80`), а у порта
/// гейт KDR-83 закрывает активность в тот же кадр, когда открывает очередь, — поэтому
/// очередь хранится здесь и доигрывается насосом ходьбы ([`Self::advance_walk_reaction`]).
/// Наблюдаемая последовательность та же, что у оригинала: кадры съедаются выстрелами
/// по одному, после опустошения декоратор перестаёт есть кадры (`sub_5BFE50` → 0).
pub(in crate::level::scene) struct WalkReaction {
    /// Кого стреляют — владелец цепочки `sub_5BFA80` (поле `+48` оригинала).
    pub(in crate::level::scene) walker: usize,
    /// Номера тел, готовых стрелять, в ПОРЯДКЕ МНОЖЕСТВА (`std::set` — возрастание
    /// номера; pop начала = `erase(begin())` в `sub_5BFE50`). Кормление —
    /// `MarkerObserver sub_5C0100` через вопрос готовности `sub_528110`
    /// ([`Self::may_react_at`]).
    pub(in crate::level::scene) queue: std::collections::VecDeque<usize>,
}

/// `dword_703F18` `react_prb_factor = 25.0` — знаменатель ролла реакции `sub_528110`:
/// `(реакция_реактора − реакция_ходока) / 25.0 > rand(0..1)`. Значение из парсера
/// `sub_531020` ([ДАН], золотая таблица в заметке `sub_5275C0`: сосед
/// `pick_up_mps_per_kg = 1.0`, `snapshot_mps_factor = 2.5` подтверждены дизом).
pub(in crate::level::scene) const REACT_PRB_FACTOR: f32 = 25.0;

impl GameScene {
    /// Start `index` walking along an already-built route -- the half of
    /// [`Self::start_move_to_cursor`] that has nothing to do with the cursor.
    ///
    /// Split out so an AI body walks through EXACTLY the same mover the player's own click builds
    /// ([`crate::logic::movement::MovingBody::start`], `sub_5BB8B0`'s first-step gate and all).
    /// `false` when the walk did not start: no movement snapshot, no measurable speed, or the gate
    /// refusing the first step.
    ///
    /// `mask` is `sub_5AD870`'s own third argument — the decorator switch board. This port reads one
    /// bit of it here, [`crate::logic::activity::DRV_PATH_SHOW`], which is what builds `PathShowDrv`
    /// and therefore lights hex overlay layer 0 ([`ActiveMovement::path_shown`]); the rest of the
    /// word is carried by the callers for the same reason the shoot masks are, so the difference
    /// between a player order and an AI one survives in the code rather than being flattened.
    ///
    /// # P1-15: this line IS `RealEntity`'s slot 8, `sub_449ED0` — and slot 7 is script-only
    ///
    /// The audit filed the `RealEntity` mover pair (`sub_448EA0` slot 7 / `sub_449ED0` slot 8) as
    /// port debt. It is half debt: the two differ by ONE latch, and the half this port actually
    /// reaches is already right here. The chain, read end to end in the corpus (Hex-Rays only, no
    /// instruction was walked for this note):
    ///
    /// ```text
    /// sub_5BB8B0  MoveActivity::step, one-shot first-step block (the gate MovingBody::start is)
    ///   entity = activity[+56];  observer = sub_5164E0(entity) = entity[+16]   // its Graph* twin
    ///   activity[+76] != 0 ? observer->slot7(path, controller)                 // FORCED
    ///                      : observer->slot8(path, controller)                 // DEFAULT
    /// sub_547550 / sub_5475A0   GraphHuman::slot8 / GraphVehicle::slot8
    ///   -> entity->slot8(flags, path, controller)      // flags 8, or 0x100 when GraphHuman+44 == 1
    /// sub_449ED0  RealEntity::slot8: if (this[+596] == 0) { this[+44] = new mover(sub_44E1C0) }
    /// sub_448EA0  RealEntity::slot7: the same, unconditional, and it SETS this[+596] = 1
    /// ```
    ///
    /// `activity[+76]` is the MoveActivity constructor's last argument (`sub_5BB5D0`:
    /// `*((_BYTE *)this + 76) = a6`), which `sub_5AD870` fills with `(mask & 0x80000) != 0` — the
    /// same activity mask [`crate::logic::activity`] already carries. **All 22 call sites of
    /// `sub_5AD870` in the image were read:** the click-to-move path (`sub_5683A0`, `sub_568480`,
    /// `sub_568640`) passes `0x8FBB`, every AI `think*` passes `0x3A7`/`0x227`/`0x47`/`0x27`/`0x42`
    /// (and `0x87`/`0x187`/`0x3` through `sub_5B81B0`), and **exactly one caller sets `0x80000`** —
    /// `sub_633810`, slot 5 of the scripted scenario action `PoL::MovePersonAct`. So in the whole
    /// original, the player and the AI both take the DEFAULT branch, and only a script forces.
    ///
    /// Therefore this method is `sub_449ED0` with an always-false condition, and that is not an
    /// approximation. `RealEntity+596` is written in exactly four places, and **`sub_448EA0` is the
    /// only one that raises it**: the constructor `sub_442070` zeroes it, `sub_443880` (the clip
    /// family picker this crate already reproduces as
    /// [`crate::logic::movement::action_for`]) zeroes it before delegating to slot 4, and
    /// `Person::update` (`sub_44AF50`) zeroes it when the mover's own tick answers `0` — which is
    /// [`Self::advance_active_movement`] dropping [`Self::active_movement`] on arrival, the same
    /// place the original deletes the mover and nulls `+44`. With no script-action runtime in this
    /// port there is nothing that can raise the latch, so reproducing the test would add a field no
    /// code path could ever make `true`. Not written, on purpose —
    /// `docs/06-spec-driven-porting.md`. The forced setter, the latch and `RealEntity`'s slot 4
    /// (`sub_449280`, which hands back the speed unchanged instead of calling `sub_448B40` while
    /// the latch is up) are recorded in `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// The third argument both slots pass on (`sub_44E1C0`'s `a5`, the mover's own `+16`) is the
    /// activity's `MovementController` subobject (`sub_5BB5D0`: `this + 20` holds
    /// `PoL::MovementController::vftable`) — the per-hex deduct-then-ask chain
    /// [`crate::logic::movement::MovingBody::advance`] already runs inline.
    pub(in crate::level::scene) fn start_move_along(
        &mut self,
        index: usize,
        path: &[usize],
        mask: u32,
    ) -> bool {
        // The fifth place a corpse had to be stopped, and the one the first pass missed --
        // a live run walked a DEAD body across the map on the move points it had left when it
        // died. Every route into the mover goes through here, so this is the gate.
        if self.is_gone(index) {
            eprintln!(
                "kdr level {}: body {index} is dead and cannot move",
                self.level_name
            );
            return false;
        }
        // п.24 аудита: вес спрашивается ЗДЕСЬ и ПО ЖИВЫМ данным — как читатели
        // оригинала (`sub_581A90` перевеса, `sub_516B20` предела): снимок загрузки мог
        // протухнуть подбором/торговлей/раной, пересчёт тот же, что у построителя.
        self.refresh_movement_of(index);
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return false;
        };
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        let Some(movement_snapshot) = placement.movement.clone() else {
            eprintln!(
                "kdr level {}: body #{index} sys_name={:?}: no movement snapshot (vehicle/trader, \
                 or unit_inv.txt unavailable) -- cannot walk it",
                self.level_name, placement.sys_name
            );
            return false;
        };
        let Some(speed) = placement.move_speed() else {
            eprintln!(
                "kdr level {}: body #{index} sys_name={:?}: no measurable {:?}/{:?} root-motion \
                 speed -- cannot move it",
                self.level_name, placement.sys_name, placement.stance, placement.gait
            );
            return false;
        };
        // The LIVE balance, not the turn-start snapshot -- a body that already walked this
        // turn gets exactly what it has left (`PopulationPlacement::current_mp`'s own doc).
        let current_mp = placement.current_mp.unwrap_or(0);
        let start_position = Vec3::from_array(placement.position);
        let start_facing = placement.facing_degrees.to_radians();
        let hex_center = |hex: usize| sealed.hexes[hex].center;
        // D1: which movement-point decorators this ORDER carries, read off its own flag word
        // rather than assumed. `UpdateMPDrv` (`0x1`) is the only class that spends a point, and it
        // still only spends in combat (`sub_518DF0`'s own `sub_5C3800` gate); the two limiters
        // (`0x4`/`0x8`) are what refuse a move and cut a route short. Every order this port issued
        // before D1 carries one of each, so both expressions are exactly the old `self.combat_mode`
        // and the old unconditional gate for the player and the AI; a SCRIPTED walk (`0x80020`)
        // carries none of the three. See `crate::logic::activity`'s constants for the disassembly.
        let bills_movement_points = mask & activity::DRV_UPDATE_MP != 0 && self.combat_mode;
        let mp_limited = mask & activity::DRV_MOVE_POINT_LIMITERS != 0;
        let Some(body) = movement::MovingBody::start(
            start_position,
            start_facing,
            path,
            hex_center,
            current_mp,
            movement_snapshot.mp_per_hex,
            movement_snapshot.overloaded,
            bills_movement_points,
            mp_limited,
            speed,
            self.anispeed,
        ) else {
            // [ДИЗ sub_572470] Калькулятор цены маршрута оригинала при `вес > лимита` печатает в
            // бегущую строку `gf_weight_overload` («Слишком большой вес.», цвет 0xFF00) — без
            // неё отказ первого шага выглядит как «сломалась ходьба» (живой баг владельца
            // 29.09: награда Билла перевесила лимит). MP-ветка у оригинала сообщения не несёт.
            if movement_snapshot.overloaded {
                let line = self.strings.get("gf_weight_overload").to_owned();
                self.post_message(line);
            }
            eprintln!(
                "kdr level {}: body #{index}: {} on a {}-hex route -- not moving (sub_5BB8B0's \
                 first-step gate)",
                self.level_name,
                if movement_snapshot.overloaded {
                    format!(
                        "carrying {:.1} of a {:.1} limit",
                        movement_snapshot.carried_weight, movement_snapshot.max_weight
                    )
                } else {
                    format!(
                        "{current_mp} MP does not buy a single {}-MP hex",
                        movement_snapshot.mp_per_hex
                    )
                },
                path.len()
            );
            return false;
        };
        // `CameramanImp` slot 3 (`sub_52AB50`) is consulted when the activity is BUILT, and
        // its answer only decides whether a focus object exists -- see `ActiveMovement::camera_follows`.
        let camera_follows = self.shows_move_of(index);
        // WHO walks, FROM where, TO where -- in both hex indices and world coordinates.
        // Reading a live log back used to be impossible: the line named a body and a hex count, so
        // "who went where on the map" could not be answered at all.
        let from_hex = placement.hex;
        let to_hex = path.last().copied().unwrap_or(from_hex);
        let from_xy = placement.position;
        let to_xy = sealed.hexes.get(to_hex).map_or(from_xy, |hex| hex.center);
        eprintln!(
            "kdr level {}: MOVE body #{index} {:?} [{}] hex {from_hex} ({:.1},{:.1}) -> \
             hex {to_hex} ({:.1},{:.1}) | {:?}/{:?} {} of {} hexes \
             (mp_per_hex={} mp={current_mp} combat_mode={} speed={speed:.2}u/s camera={})",
            self.level_name,
            placement.sys_name,
            placement.team,
            from_xy[0],
            from_xy[1],
            to_xy[0],
            to_xy[1],
            placement.stance,
            placement.gait,
            body.affordable_hexes(),
            path.len(),
            movement_snapshot.mp_per_hex,
            self.combat_mode,
            if camera_follows { "follows" } else { "hidden" },
        );
        // `PathShowDrv::ctor` (`0x5C0190`): the grey route lights HERE, when the order builds the
        // activity — `sub_5478C0(0, path)` @ `0x5C01F8` then `sub_547BB0(0, 1)` @ `0x5C0208`. The
        // layer's content is read live off this mover (`Self::moving_route_hexes`), so there is
        // nothing to copy; what has to be recorded is only whether the bit was in the order at all.
        let path_shown = mask & activity::DRV_PATH_SHOW != 0;
        // The two interrupt drivers (bit `0x100` + bit `0x200`) and the message bit
        // (`0x8000`) — all read off the SAME word, exactly as `sub_5AD870`'s own gates read them.
        // The known-hostiles snapshot is the analogue of both drivers' "already known" state at
        // activity build time: a hostile in sight NOW will not interrupt this walk; one that
        // enters sight LATER (per entered hex) will.
        //
        // For a SQUAD walker the "already known" state also carries the level-long
        // «уже видели» memory ([`Self::ever_seen_hostiles`]) — the same union the original's
        // `ReactionDrv` ctor performs when it pre-fills its known set from the walker's row of
        // the visibility matrix ([ДИЗ `sub_5BFA80`]), whose keys are the enemies ever spotted.
        // Hostiles in sight NOW are recorded INTO the memory: entering visibility is what
        // inserts a target's key into the original's matrix, walk interrupted or not.
        let interruptible = mask & activity::DRV_SPOT_INTERRUPT != 0;
        let spot_message = mask & activity::DRV_SPOT_MESSAGE != 0;
        // Бит 0x20 = «разрешение урона опасной зоны» (`PassDrv` mode 6, см.
        // [`activity::DRV_ZONE_DAMAGE`]) — читается с того же слова, что и соседние биты.
        let zone_damage = mask & activity::DRV_ZONE_DAMAGE != 0;
        // `DecAccuracyDrv` — тоже декоратор ТОГО ЖЕ слова, и те же три
        // условия фабрики (`sub_5AD870`): бит `0x800`, человек, режим бега на построении.
        // Человек ≙ «объект даёт HumanEntity»: у порта это всё, что не `tech.txt`-техника
        // ([`PopulationPlacement::is_vehicle`]) — торговец тоже человек. У маршрута без
        // таблиц (`unit_inv` нет) множителя штрафа не бывает, и честный ответ — не заводить
        // драйвер вовсе.
        let run_accuracy = mask & activity::DRV_ACCURACY_FALL != 0
            && !self.body(index).is_vehicle
            && self.body(index).gait == movepoints::Gait::Run
            && self.unit_inv.is_some();
        let known_hostiles = if interruptible {
            let placement = self.body(index);
            let mut known: std::collections::HashSet<usize> = self
                .hostiles_in_sight_of_walk(
                    index,
                    placement.hex,
                    Vec3::from_array(placement.position),
                    placement.facing_degrees,
                    &std::collections::HashSet::new(),
                )
                .into_iter()
                .collect();
            if placement.team == squad::PLAYER_TEAM {
                self.ever_seen_hostiles.extend(known.iter().copied());
                // То же событие первой встречи держит список значков формы
                // (+148) — [`Self::memorize_sighted`].
                self.memorize_sighted(known.iter().copied());
                known.extend(self.ever_seen_hostiles.iter().copied());
            }
            known
        } else {
            std::collections::HashSet::new()
        };
        // п.2-бис: заказ телу, у которого уже идёт ходьба — семантика пары слотов
        // `RealEntity` [ДИЗ sub_449ED0 (default) / sub_448EA0 (forced)], прочитанная с
        // инструкций, не подобранная:
        //
        // ```text
        // sub_448EA0 slot 7 (forced, бит 0x80000 слова): безусловно
        //   if (mover != old) delete old; this[+44] = mover; this[+596] = 1;   // лэтч ВВЕРХ
        // sub_449ED0 slot 8 (default): if (this[+596] == 0) { delete old; this[+44] = mover }
        //   // лэтч поднят → НОВЫЙ мувер НЕ создаётся вовсе: заказ молча отброшен
        // Person::update (sub_44AF50): тик мувера ответил 0 → this[+596] = 0   // лэтч вниз
        // ```
        //
        // Лэтч стоит РОВНО на принуждённой ходьбе — а принуждённой у оригинала бывает только
        // скриптовая (`0x80020` — единственный литерал с битом `0x80000` из всех 22 вызовов
        // `sub_5AD870`, см. док [`Self::start_move_along`] выше). Поэтому:
        // * скриптовый заказ поверх ЛЮБОЙ ходьбы того же тела — ЗАМЕНА (слот 7), старая
        //   гибнет там, где успела дойти;
        // * обычный заказ (игрок/ИИ) поверх обычной ходьбы того же тела — ЗАМЕНА (слот 8 при
        //   спущенном лэтче);
        // * обычный заказ поверх СКРИПТОВОЙ ходьбы того же тела — ОТКАЗ (лэтч поднят, слот 8
        //   no-op): катсцену нельзя перебить кликом. На практике игрока туда не пускает и
        //   `sub_569F30` ([`Self::player_input_locked`]); эта ветка — та же истина со стороны
        //   самого слота.
        //
        // Заказ ДРУГОМУ телу никого не трогает — слоты пер-тельные, ходьбы параллельны.
        let forced_order = mask & activity::DRV_FORCED_MOVER != 0;
        if let Some(slot) = self.active_movements.iter().position(|m| m.index == index) {
            let current_is_forced =
                self.active_movements[slot].mask & activity::DRV_FORCED_MOVER != 0;
            if !forced_order && current_is_forced {
                let who = self
                    .try_body(index)
                    .map_or("?", |placement| placement.sys_name.as_str());
                eprintln!(
                    "kdr level {}: move order for #{index} {who:?} REFUSED: the body is walking \
                     a FORCED (scripted) route -- RealEntity+596 latch (sub_449ED0)",
                    self.level_name
                );
                return false;
            }
            // ЗАМЕНА: у оригинала позиция сущности — это и есть позиция мувера (мувер пишет её
            // каждый тик), тело остаётся там, куда дошло. Порт держит живую позу ходьбы на
            // [`ActiveMovement::body`] — прежде чем строить новую ходьбу, впишем её в placement,
            // иначе новый маршрут поедет от СТАРТА старого.
            let replaced = self.active_movements.remove(slot);
            if let Some(placement) = self.try_body_mut(index) {
                placement.position = replaced.body.position().to_array();
                placement.facing_degrees = replaced.body.facing().to_degrees();
                if let Some(hex) = replaced.body.reached_hex() {
                    placement.hex = hex;
                }
            }
            let who = self
                .try_body(index)
                .map_or("?", |placement| placement.sys_name.as_str());
            eprintln!(
                "kdr level {}: move order for #{index} {who:?} REPLACES its own walking route \
                 (per-body mover, sub_449ED0/sub_448EA0)",
                self.level_name
            );
        }
        self.active_movements.push(ActiveMovement {
            index,
            body,
            camera_follows,
            path_shown,
            interruptible,
            spot_message,
            known_hostiles,
            gated_hexes: 0,
            zone_damage,
            fire_billed_hexes: 0,
            run_accuracy,
            mask,
        });
        // п.31 аудита (§A8): старт НЕ-стрелковой активности — `ActivityStatusSender`
        // кладёт в флаги слово `1` (`sub_583B20`), биты «снова та же цель»/«попал» и счётчик
        // промахов гаснут ([`Self::shoot_voice_other_activity`]).
        self.shoot_voice_other_activity(index);
        // Телеметрия headless-прогона: ходьба НАЧАЛАСЬ.
        self.note_trace(
            "walk_start",
            Some(index),
            None,
            format!(
                "from_hex={from_hex} to_hex={to_hex} path_len={}",
                path.len()
            ),
        );
        // The layer just changed content (it was empty, now it is the whole route) -- the frame's
        // own cache key covers this too, but a caller that never renders (a capture, a test)
        // deserves the same signal every other content change already sets.
        self.grid_overlay_dirty = true;
        if camera_follows {
            // Блок E: the take `sub_52AB50` builds for a watched activity, plus its first
            // `LookAt`. (This comment used to read "`sub_5B8B80`'s single `LookAt`" — that is
            // `ShockBehaviour`, a different class with a genuinely one-shot focus; see
            // `Self::look_at_shown_activity`.) Issued HERE rather than beside the `shows_move_of`
            // call above only because the `sealed_grid` borrow is still live up there.
            self.look_at_shown_activity(index);
        }
        true
    }

    /// (глазной прогон 09.09, пункт 2.2: «по факту он с трамваем никуда не ехал»):
    /// финал ходьбы НОСИТЕЛЯ перевозит и его пассажиров.
    ///
    /// У оригинала клетки у сидящего нет вовсе — он снят с сетки при посадке (`sub_55D000`) и ни
    /// один писатель поля клетки при езде носителя его не трогает (разведка
    /// `docs/audit/2026-09-09-kdr144-crew-of-vanishing-carrier.md` §2: в `sub_5BB5D0`/`5BB8B0`/
    /// `5BBA40` нет ни одного `sub_515EE0`), «где сидящий» решается запросом носителя. У порта
    /// слепок `hex`/`position` ЕСТЬ, и устаревший экземпляр уже показал себя живым прогоном:
    /// высадка без курсора и диагностики мерились от ТОЧКИ ПОСАДКИ. Перенос вслед за носителем —
    /// та же инварианта, что у финала высадки `sub_582180` («вышел у машины»).
    pub(in crate::level::scene) fn carry_riders_to(
        &mut self,
        carrier: usize,
        final_hex: Option<usize>,
        final_position: Vec3,
    ) {
        let riders: Vec<usize> = self
            .entities
            .walk(
                registry::KIND_PEOPLE,
                registry::ANY_TEAM,
                registry::PLACE_IN_CARRIER,
            )
            .filter(|(_, entry)| entry.payload().carrier() == Some(carrier))
            .map(|(passenger, _)| passenger)
            .collect();
        for rider in riders {
            if let Some(placement) = self.try_body_mut(rider) {
                placement.position = final_position.to_array();
                if let Some(hex) = final_hex {
                    placement.hex = hex;
                }
            }
        }
    }

    /// b: advances every live walk in [`Self::active_movements`] by `dt` real seconds --
    /// [`Self::tick`]'s own caller, every frame. п.2-бис: насос итерирует КАЖДУЮ пер-тельную
    /// ходьбу, как кадр оригинала тикает мувер КАЖДОЙ сущности (`Person::update` `sub_44AF50`
    /// → `sub_4507D0` → `sub_4501A0` по всем телам); до этого порт держал один слот на сцену.
    /// Once a walk finishes ([`crate::logic::movement::MovingBody::is_arrived`]),
    /// [`Self::complete_walk`] updates the walked body's OWN [`PopulationPlacement`]
    /// (`hex`/`position`) to where it ended up -- so occupancy/picking/a future overlay all see
    /// the body at its new spot, not its stale spawn-time one -- and drops the walk.
    /// `facing_degrees` is likewise refreshed to the mover's own final heading, converted back
    /// from radians.
    ///
    /// The walker's LIVE movement-point balance
    /// ([`crate::logic::movement::MovingBody::mp_remaining`]) is written back into its own
    /// [`PopulationPlacement::current_mp`] on EVERY tick, not just on arrival. The NUMBER is what
    /// the original keeps live mid-walk: `sub_518DF0` fires event `0x0A` on every deduction and the
    /// HUD is subscribed to it. (The highlighted move RANGE is not -- see
    /// [`Self::grid_overlay_layers`]'s "when `front` is rebuilt" section; it is rebuilt once, when
    /// the activity queue drains.) The route is walked whole or cut short by that balance running
    /// out (`crate::logic::movement`'s own module doc); either way the body's `hex`/`position` end
    /// up wherever it actually STOPPED ([`crate::logic::movement::MovingBody::reached_hex`]), not at
    /// the route's nominal end.
    pub(in crate::level::scene) fn advance_active_movement(&mut self, dt: f32) {
        // (`ReactionDrv`, `sub_5BFE50`-тик ≙ `sub_5C0030`'s slot-1): очередь
        // реакции ест кадры ДО всякого продвижения — в том числе ПОСЛЕ того, как гейт
        // KDR-83 уже закрыл активность (у оригинала refusal доходит до шага лишь после
        // опустошения очереди; здесь активность закрыта раньше, а очередь доигрывает
        // выстрелы поверх закрытой ходьбы).
        if self.advance_walk_reaction() {
            return;
        }
        let mut slot = 0usize;
        while slot < self.active_movements.len() {
            let Some(active) = self.active_movements.get_mut(slot) else {
                break;
            };
            active.body.advance(dt);
            let index = active.index;
            let walker = index;
            let live_mp = active.body.mp_remaining();
            let arrived = active.body.is_arrived();
            if let Some(placement) = self.try_body_mut(index) {
                if placement.current_mp.is_some() {
                    placement.current_mp = Some(live_mp);
                }
            }
            if !arrived {
                // «давить врагов» / «доехал и встал»: на каждой ВОШЕДШЕЙ клетке носитель
                // проверяет клетки стопы ([`Self::crush_enemies_under`] ≙ PassDrv): враги гибнут,
                // не-давимое тело (мирный/техника) под стопой останавливает машину — маршрут
                // обрывается тем же финишем, что и обнаружение врага.
                let Some(active) = self.active_movements.get(slot) else {
                    break;
                };
                let crossed = active.body.hexes_traveled();
                if crossed != active.gated_hexes {
                    let walker = active.index;
                    let live_hex = active
                        .body
                        .reached_hex()
                        .unwrap_or_else(|| self.body(walker).hex);
                    let position = active.body.position();
                    let facing = active.body.facing();
                    let zone_damage = active.zone_damage;
                    let fire_asked = active.fire_billed_hexes;
                    if self.crush_enemies_under(walker, live_hex) {
                        eprintln!(
                            "kdr level {}: body #{walker}: a non-crushable body is under the \
                             hull at hex {live_hex} -- halting, \"доехал и встал\" (PassDrv)",
                            self.level_name
                        );
                        self.halt_walk_at_hex(walker, live_hex, position, facing);
                        continue;
                    }
                    // ≙ тик опасной зоны `PassDrv` (слот 3 `sub_5BF2B0`): на каждом
                    // ВОШЕДШЕМ шаге маршрута тело смотрит клетку под собой (`cell+0x2C`) и
                    // горит, если шаг был по огню — счётчик `strategy[+88]`, КАЖДЫЙ 5-й шаг —
                    // урон. Свой счётчик спросанных гексов: общий с давкой гейт живёт с
                    // частотой кадров, а шагам сквозь огонь нужна строгая пошаговость.
                    if crossed != fire_asked {
                        self.scorch_walker_on_fire(walker, live_hex, zone_damage);
                        if let Some(active) = self.active_movements.get_mut(slot) {
                            active.fire_billed_hexes = crossed;
                        }
                    }
                }
                // The walk goes on -- but the chain's slot-2 question is asked once per
                // ENTERED hex, exactly where `sub_5BBA40` asks it (bill first, then ask), and a
                // newly seen hostile closes the activity the same way a refused step does.
                // п.2-бис: вопрос задаётся ЭТОЙ ходьбе (`walker`), не «единственному слоту».
                if self.interrupt_walk_on_new_enemy(walker) {
                    // активность закрыта гейтом — слот освободился, не двигаем его
                    continue;
                }
                slot += 1;
                continue;
            }
            let active = self.active_movements.remove(slot);
            self.complete_walk(active, live_mp);
            // следующий ходок съехал в этот же слот — не двигаем
        }
    }

    /// п.2-бис: хвост ПРИБЫТИЯ одной ходьбы — то, что до единого слота было телом
    /// [`Self::advance_active_movement`]. Выделен, потому что насос теперь итерирует
    /// пер-тельные ходьбы и хвост зовётся на КАЖДОЙ прибывшей (одним кадром могут
    /// прибыть несколько). Порядок внутри — прежний, пофамильно: счётчики гейтов,
    /// необследуемая ходьба в лог, код 7, финальный огонь, штраф бега, стоп-кадр,
    /// трасса, позиция, пассажиры, разворот, слои, боевой режим, отложенные подходы.
    pub(in crate::level::scene) fn complete_walk(&mut self, active: ActiveMovement, live_mp: i32) {
        let index = active.index;
        let final_position = active.body.position();
        let final_facing = active.body.facing();
        let final_hex = active
            .body
            .reached_hex()
            .or_else(|| self.try_body(index).map(|p| p.hex));
        // Финальный шаг маршрута — тоже шаг. Гейт огня живёт в `!arrived`-ветке,
        // а кадр прибытия туда не доходит: счётчики снимаем ДО сброса активности.
        let fire_crossed = active.body.hexes_traveled();
        let fire_asked = active.fire_billed_hexes;
        let zone_damage = active.zone_damage;
        let run_accuracy = active.run_accuracy;
        // A walk the camera was NOT following still ran, hex by hex, for as many frames as
        // any other -- this line is here to make that visible in a live run, because the previous
        // revision skipped such walks entirely and nothing in the log said so.
        if !active.camera_follows {
            let name = self
                .try_body(index)
                .map_or("?", |placement| placement.sys_name.as_str());
            eprintln!(
                "kdr level {}: ARRIVED body #{index} {name:?} at hex {:?} ({:.1},{:.1}) -- \
                 unwatched walk, played in full (sub_52AB50)",
                self.level_name, final_hex, final_position.x, final_position.y,
            );
        }
        // п.2-бис: ходьба уже снята с вектора вызывающим — здесь только её хвост.
        // (G5): движение доиграло — на ПУСТОМ балансе это код `7`
        // «кончились мувпоинты» (`sub_5AD6D0(this+8, 7)`): завершение хода — событие
        // активности, а не вывод узла из `can_act`. Компьютерным телам — у ходока-игрока
        // узла нет, и номер после смерти переиспользуется (та же оговорка, что у канала
        // KDR-113). Потребление — [`Self::take_move_points_interrupt`] стороной ИИ.
        if live_mp <= 0
            && self
                .try_body(index)
                .and_then(|placement| turn::side_of_team(&placement.team))
                .is_some_and(|side| side != turn::Side::Player)
        {
            self.move_point_interruptions.insert(index);
        }
        // И сразу гейт огня по ФИНАЛЬНОМУ гексу — тело вошло на него в этом же
        // кадре, где маршрут объявил себя дошедшим.
        if fire_crossed != fire_asked {
            if let Some(hex) = final_hex {
                self.scorch_walker_on_fire(index, hex, zone_damage);
            }
        }
        // Штатный финиш — ТОЖЕ завершение активности, слот 1 `DecAccuracyDrv`
        // (`sub_5C0720`, `a3 == 0`). Счётчик слота 2 к этому моменту = все вошедшие гексы
        // (финальный — тоже вошёл, тот же порядок биллинга, что у гейта огня выше); после
        // списания драйвер отцепляет тело — вторично довершить активность нельзя.
        if run_accuracy {
            self.apply_run_accuracy_fall(index, fire_crossed);
        }
        // c: this body's `crate::level::skin_pass::Instance` is (still) playing `Action::Walk`
        // -- record it so the NEXT `Self::render` pushes exactly one `Action::Stay` request
        // (`Self::just_stopped_movement`'s own doc), the same way it already pushes one for a body
        // that just STARTED walking (`Self::active_movement_action`).
        self.just_stopped_movements.push(index);
        // Телеметрия headless-прогона: ходьба ЗАКОНЧИЛАСЬ (дошёл или ОД кончились).
        self.note_trace(
            "walk_end",
            Some(index),
            None,
            format!(
                "hex={} ({:.1},{:.1})",
                final_hex.map_or(-1, |hex| hex as i64),
                final_position.x,
                final_position.y
            ),
        );
        if let Some(placement) = self.try_body_mut(index) {
            placement.position = final_position.to_array();
            if let Some(hex) = final_hex {
                placement.hex = hex;
            }
        }
        // (глазной прогон 09.09, пункт 2.2: «по факту он с трамваем никуда не ехал»):
        // если ходок — НОСИТЕЛЬ, его пассажиры приехали вместе с ним — [`Self::carry_riders_to`].
        self.carry_riders_to(index, final_hex, final_position);
        // ⛔ Through the seam, and AFTER the position is stored -- the push carries both, so the
        // order matters. This writer was the only one of the three that already reached the GPU,
        // and it did so by accident (it sits on the walking path); routing it here too means all
        // three now share one rule. See [`Self::set_body_facing`].
        self.set_body_facing(index, final_facing);
        // A completed walk moved the anchor's own hex -- the cached wave flood/front/path overlay
        // (`Self::anchored_overlay`) was computed against the OLD hex and is now stale regardless
        // of whether `Self::overlay_anchor_hex` itself changed value (the anchor is often the SAME
        // selected body that just finished walking). `Self::grid_overlay_layers`'s own cache-key
        // check only compares hex VALUES, so an anchor that moved (a different hex, same role) is
        // already caught there -- this clears the cache outright so a body that somehow ends up
        // back on its own anchor hex (not reachable today, since a route target is never the start
        // hex, but not worth relying on) does not read a stale field either.
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        // A body that just moved changed who can see whom -- `sub_5C3A80` is subscribed to
        // exactly that event in the original (`Self::recompute_combat_mode`'s own doc on how coarse
        // this port's "at the end of a walk" stand-in is).
        self.refresh_combat_mode();
        // Блок C, гейт 4: подход завершён. В оригинале это слот 6 `EntityUseManager`
        // (`sub_56FD70`), который висит на завершении `MoveActivity` -- здесь то же место в тех же
        // терминах порта. Отложенная торговля снимается, чем бы ни кончился подход (одна цель --
        // один клик), но только если дошёл ИМЕННО тот боец — пер-тельный слот ходьбы
        // (`Self::active_movements`), чужие ходьбы этот хвост не трогает.
        if self
            .pending_use
            .is_some_and(|pending| pending.actor == index)
        {
            let pending = self.pending_use.take().expect("checked above");
            self.finish_use_approach(pending);
        }
        // То же место для взлома: `sub_56AE20` состояние `2` -> `sub_570460`. Снимается всегда,
        // дошёл боец или нет, — один клик даёт ровно одну попытку.
        if self
            .pending_hack
            .is_some_and(|pending| pending.actor == index)
        {
            let pending = self.pending_hack.take().expect("checked above");
            self.finish_hack_approach(pending);
        }
        // То же место для посадки — `sub_56AE20` состояние `2` -> слот 3 (поворот) и
        // слот 2 (`ShipmentActivity`). Снимается всегда, дошёл или нет.
        if self
            .pending_shipment
            .is_some_and(|pending| pending.passenger == index)
        {
            let pending = self.pending_shipment.take().expect("checked above");
            self.finish_shipment_approach(pending);
        }
        // То же место для вскрытия объекта: `sub_56AE20` состояние `2` -> слот 2
        // `sub_567E20` (`Self::finish_object_use`). Снимается всегда, дошёл боец или нет, --
        // один клик даёт ровно одну попытку.
        if self
            .pending_object_use
            .as_ref()
            .is_some_and(|pending| pending.actor == index)
        {
            let pending = self.pending_object_use.take().expect("checked above");
            let (landed, storebox_opened) = self.finish_object_use(pending.clone());
            if storebox_opened {
                self.open_storebox_window(&pending.name);
            }
            if !landed {
                eprintln!(
                    "kdr level {}: the object use at hex {} did not land -- the actor never \
                     reached the goal, slot 2 (sub_567E20) never ran, nothing opens",
                    self.level_name, pending.goal_hex
                );
            }
        }
        // То же место для полки трупа: `sub_56AE20` состояние `2` -> слот 6
        // (`sub_56FD70`) -> `Accept` -> визитор `sub_572110`. Дошёл до клетки трупа --
        // окно открыто; не дошёл (подход прервали) -- тихая отмена, один клик
        // даёт ровно одну попытку.
        if self
            .pending_corpse_use
            .as_ref()
            .is_some_and(|pending| pending.actor == index)
        {
            let pending = self.pending_corpse_use.take().expect("checked above");
            if self.try_body(pending.actor).map(|body| body.hex) == Some(pending.goal_hex) {
                self.open_corpse_shelf(pending.center);
            } else {
                eprintln!(
                    "kdr level {}: body #{} stopped short of corpse hex {} -- the approach \
                     was interrupted, Accept never runs, nothing opens (sub_570460)",
                    self.level_name, pending.actor, pending.goal_hex
                );
            }
        }
    }

    /// per-hex gate of an in-flight walk — `OpponentViewDrv`/`ReactionDrv`'s answer to
    /// the chain's slot-2 question, asked ONCE PER ENTERED HEX (`sub_5BBA40`'s own order: bill,
    /// then ask; `sub_5BB8B0` asks the same slot before the very first step, which is the moment
    /// [`Self::start_move_along`] takes its known-hostiles snapshot instead). A walk whose word
    /// carried neither driver bit — the scripted `0x80020` — is never asked, exactly as the
    /// original's cutscene walks are never interrupted.
    ///
    /// The question itself: does the walker see a HOSTILE that was not in sight when the walk
    /// started ([`ActiveMovement::known_hostiles`])? For a team-4 walker the original asks the
    /// TEAM vismap (`OpponentViewDrv`'s ctor subscribes to `sub_52BB60` — what ANY squad member
    /// sees), for everybody else their own one; the hostile test on the notified body is
    /// `sub_5767A0(walker, body)` ([`Self::hostile_between`], one-way). The first new hostile
    /// (smallest body number — a `std::set`'s own `begin()`, which is the order `sub_5C0F20`
    /// walks its set in) closes the activity: the body parks on the hex it is standing on, the
    /// route is dropped, and — on the player's `0x8000` bit — the message pane carries the
    /// `enemy_spotted` line (`sub_5C0FF0`'s mode-2 branch).
    ///
    /// ⛔ → the original's OTHER half of this moment — `ReactionDrv`'s reaction shot
    /// (`sub_5BFE50` → `sub_5AE2E0(enemy, …, 0x17087, "shoot at the walker")`) — IS reproduced,
    /// fed at this same gate: every newly seen hostile passes the readiness question
    /// [`Self::may_react_at`] (`sub_528110`), and those who pass open the queue
    /// ([`Self::walk_reaction`]) the walk pump then discharges one shot per frame. The stop
    /// itself is `OpponentViewDrv`'s doing and stays as it was.
    /// п.2-бис: гейт спрашивается у КОНКРЕТНОГО ходока (`walker`), как слот-2 цепочки
    /// спрашивается у конкретной активности. Возврат — закрыл ли гейт ходьбу (насос
    /// тогда не двигает слот). `false` — «идёт дальше».
    pub(in crate::level::scene) fn interrupt_walk_on_new_enemy(&mut self, walker: usize) -> bool {
        let Some(active) = self
            .active_movements
            .iter()
            .find(|active| active.index == walker)
        else {
            return false;
        };
        if !active.interruptible {
            return false;
        }
        let crossed = active.body.hexes_traveled();
        if crossed == active.gated_hexes {
            return false;
        }
        let live_hex = active
            .body
            .reached_hex()
            .unwrap_or_else(|| self.body(walker).hex);
        let live_position = active.body.position();
        let live_facing = active.body.facing().to_degrees();
        let known = active.known_hostiles.clone();
        // The whole set, not just its first body — every NEWLY seen hostile is a
        // marker event (`sub_5C0100`'s own feed), and each gets its own readiness question.
        let spotted =
            self.hostiles_in_sight_of_walk(walker, live_hex, live_position, live_facing, &known);
        let Some(enemy) = spotted.first().copied() else {
            if let Some(active) = self
                .active_movements
                .iter_mut()
                .find(|active| active.index == walker)
            {
                active.gated_hexes = crossed;
            }
            return false;
        };
        // п.31 аудита (§A8): то же событие первой встречи слышит и `VisSndPlayer` ХОДОКА
        // (`sub_583BF0`; в оригинале — переход ячейки его СОБСТВЕННОЙ строки матрицы). Любая
        // сторона: вражеский ходок, увидев бойца отряда, говорит «enemy sighted» своей схемой.
        // Полный видимый-враждебный список — тем же вопросом, что и `spotted`, но с пустой
        // памятью (эскалации `treatment` нужна сумма опасности по ВСЕМ видимым, `sub_57FF60`).
        let visible_hostiles = self.hostiles_in_sight_of_walk(
            walker,
            live_hex,
            live_position,
            live_facing,
            &std::collections::HashSet::new(),
        );
        self.vis_snd_player_notices(walker, &spotted, &visible_hostiles);
        // The sight that stops the walk also writes the memory — the spotted
        // enemy joins «уже видели» ([`Self::ever_seen_hostiles`]; the original's matrix
        // receives the target's key at this same first-sight moment), so the NEXT route
        // past the same enemy is not interrupted again (the owner's n.log:554/593 defect).
        // Squad eyes only — see [`Self::ever_seen_hostiles`]'s doc.
        if self
            .try_body(walker)
            .is_some_and(|p| p.team == squad::PLAYER_TEAM)
        {
            self.ever_seen_hostiles.insert(enemy);
            // Значок замеченного врага ставится ЭТИМ ЖЕ событием
            // ([ДИЗ sub_570650: код 1 → sub_56C300]), а не пересборкой кадра.
            self.memorize_sighted([enemy]);
        }
        // `MarkerObserver`'s feed (`sub_5C0100`) at the same gate — every newly
        // seen hostile runs the readiness question (`sub_528110`, [`Self::may_react_at`]);
        // those who pass open the reaction queue, the walk pump discharges it one shot per
        // frame ([`Self::advance_walk_reaction`]). п.2-бис: очередь по-прежнему ОДНА
        // на сцену (не пер-тельная): реакция — очередь выстрелов, а у порта одна
        // стрелковая активность, как одна `ReactionDrv`-очередь доигрывается кадрами.
        if self.walk_reaction.is_none() {
            let ready: Vec<usize> = spotted
                .iter()
                .copied()
                .filter(|&marker| self.may_react_at(walker, marker))
                .collect();
            if !ready.is_empty() {
                self.walk_reaction = Some(WalkReaction {
                    walker,
                    queue: ready.into(),
                });
                let names = spotted
                    .iter()
                    .map(|&body| {
                        format!(
                            "#{body}{}",
                            self.try_body(body).map_or("?", |p| p.sys_name.as_str())
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                self.tech_note(format!(
                    "reaction queue open: walker #{walker}, ready [{names}] \
                     (sub_5BFA80/sub_5BFE50, 0x17087)"
                ));
            }
        }
        self.interrupt_walk_at_hex(walker, enemy, live_hex);
        true
    }

    /// Вопрос готовности реактора, `sub_528110(walker, marker)` в оригинале.
    /// Порядок вопросов — порядок тела:
    ///
    /// 1. враждебность (`sub_5767A0(walker, marker)`) — уже отвечена гейтом
    ///    [`Self::hostiles_in_sight_of_walk`], повторно не спрашивается;
    /// 2. оружие в руках (`sub_516A10(person, 1)` — ПРЕДМЕТ, не патроны;
    ///    [`Self::body_weapon`]; у техники — своя пушка `tech_weapon`, как у ветки слота 28);
    /// 3. **п.12 аудита, поле перечитано дизассемблером 2026-09-28: в БОЮ готовность
    ///    спрашивает ОЗ, ВНЕ боя — нет.** [ДИЗ 0x5281C9..0x5281D8] `cmp eax(текущие_ОЗ),
    ///    esi(цена режима sub_537EF0); jge готов; call sub_5C3800; test al,al; jnz готов` —
    ///    НЕ ГОТОВ ровно когда `ОЗ < цены && sub_5C3800()==0`, а `sub_5C3800()!=0` — «врагов
    ///    нет», ВНЕ боя ([ДИЗ 0x5C3800..0x5C380E]: `setz` от байта `+16`, куда `sub_5C3D60`
    ///    кладёт `sub_5C38F0` «есть враги»). Тот же предикат — у гейта выстрела `sub_528330`
    ///    (код 3 = `gf_no_mps`) и у панельного `sub_568A90` (`aui_no_movepnts`). Прежнее
    ///    чтение ([СЕГ], «вне боя спрашивать, в бою нет») было перевёрнуто — и противоречило
    ///    собственной модели [`Self::combat_mode`], где все ОЗ-гейты кусаются именно в бою;
    /// 4. ролл реакции: `(реакция_маркера − реакция_ходока) / [`REACT_PRB_FACTOR`] >
    ///    rand(0..1)` (`AIUtilsDetail::EntityReactionCalcer` ≙ пара
    ///    [`PopulationPlacement::reaction`] + [`PopulationPlacement::reaction_bonus`];
    ///    один бросок общего генератора на маркер — как у оригинала).
    ///
    /// Проигравший вопрос уходит в «уже известные» (set `+32` оригинала) и больше
    /// никогда не прыгнет в очередь — здесь это бесплатно: замечание уже попало в
    /// `known_hostiles`/`ever_seen_hostiles` гейта выше.
    pub(in crate::level::scene) fn may_react_at(&mut self, walker: usize, reactor: usize) -> bool {
        let Some(placement) = self.try_body(reactor) else {
            return false;
        };
        // `sub_516A10(person, 1)` — оружие в руках; техника отвечает своей пушкой.
        let Some((weapon, _ammo)) = Self::body_weapon(placement, &self.item_tables) else {
            return false;
        };
        if self.combat_mode {
            let cost = shot::mp_cost(weapon, placement.fire_mode);
            if placement.current_mp.unwrap_or(0) < cost {
                return false;
            }
        }
        let reactor_reaction = placement.reaction.unwrap_or(0) + placement.reaction_bonus;
        let walker_reaction = self.try_body(walker).map_or(0, |walker| {
            walker.reaction.unwrap_or(0) + walker.reaction_bonus
        });
        #[expect(
            clippy::cast_precision_loss,
            reason = "the engine's own int reaction stats entering a float comparison"
        )]
        let (reactor_reaction, walker_reaction) = (reactor_reaction as f32, walker_reaction as f32);
        (reactor_reaction - walker_reaction) / REACT_PRB_FACTOR > self.rng.next_f32()
    }

    /// Один кадр очереди реакции, `sub_5BFE50` (тик `ReactionDrv`).
    /// Возвращает `true`, когда кадр СЪЕДЕН реакцией и ходьба не продвигается.
    ///
    /// Порядок тела — порядок оригинала:
    ///
    /// * активность выстрела (`+44` оригинала ≙ [`Self::active_shot`]) ещё играет → кадр
    ///   съеден (`return 1`); доигравшая активность гасится обычным насосом
    ///   [`Self::advance_active_shot`];
    /// * очередь пуста → `false`: декоратор больше не ест кадры;
    /// * иначе pop НАЧАЛА множества (меньший номер тела); развалившееся тело
    ///   (`sub_515C40` ≙ [`Self::is_gone`]) пропускается БЕЗ съедания кадра;
    /// * у пропущенного-в-руках оружия нет → кадр съеден, выстрела нет
    ///   (чтение `sub_5BFE50`: `return 1` мимо создания активности);
    /// * иначе — выстрел В ХОДОКА существующим путём ([`Self::fire_between`] ≙
    ///   `sub_5AE2E0(реактор, время, 0x17087, цель)` — патроны, очки, трассер, урон
    ///   ведёт стандартная фабрика выстрела) и кадр съеден.
    ///
    /// Смерть ходока уничтожает очередь целиком: у оригинала драйвер живёт В цепочке
    /// декораторов активности движения, и с телом активность гибнет вся.
    pub(in crate::level::scene) fn advance_walk_reaction(&mut self) -> bool {
        let Some(rx) = self.walk_reaction.as_ref() else {
            return false;
        };
        let walker = rx.walker;
        if self.active_shot.is_some() {
            // `sub_5BFE50`: `*(this + 11)` играет → кадр съеден.
            return true;
        }
        if self.is_gone(walker) {
            // Тело ходока развалилось — активность движения (и её цепочка) уничтожена.
            self.walk_reaction = None;
            return false;
        }
        let mut rx = self.walk_reaction.take().expect("checked above");
        while let Some(shooter) = rx.queue.pop_front() {
            if self.is_gone(shooter) {
                // `sub_515C40` == 0 → следующий, кадр НЕ съеден.
                continue;
            }
            let armed = self
                .try_body(shooter)
                .is_some_and(|body| Self::body_weapon(body, &self.item_tables).is_some());
            if armed {
                self.fire_between(shooter, walker);
            }
            if rx.queue.is_empty() {
                self.walk_reaction = None;
            } else {
                self.walk_reaction = Some(rx);
            }
            return true;
        }
        // Очередь опустела — `sub_5BFE50` → 0, декоратор разоружается.
        false
    }

    /// The question the two drivers answer — which hostiles are in sight of THIS walk,
    /// counting the walker's own eye at its LIVE mid-walk spot. Callers pass the set of already
    /// known hostiles to subtract (empty for the snapshot, the walk's own set for the per-hex
    /// gate); the answer is sorted by body number, mirroring the `std::set` order the original's
    /// `sub_5C0F20` walks.
    ///
    /// The squad-level aggregation for a team-4 walker is the same question
    /// [`Self::icon_frame`]'s enemy column asks ("hostile AND seen by somebody of the squad");
    /// the difference is the walker's own eye, which here stands on its LIVE hex rather than its
    /// placement one ([`Self::visible_targets`] reads the placement, which a mid-walk body has
    /// not caught up with — the original detaches the walking body from the hex grid outright,
    /// `sub_55D000`/`sub_55CD10`, and its vismap works off the live world position).
    pub(in crate::level::scene) fn hostiles_in_sight_of_walk(
        &self,
        walker: usize,
        live_hex: usize,
        live_position: Vec3,
        live_facing_degrees: f32,
        known: &std::collections::HashSet<usize>,
    ) -> Vec<usize> {
        let Some(grid) = self.sealed_grid.as_ref() else {
            return Vec::new();
        };
        let Some(walker_placement) = self.try_body(walker) else {
            return Vec::new();
        };
        let squad_watch = walker_placement.team == squad::PLAYER_TEAM;
        let mut spotted: Vec<usize> = Vec::new();
        for (other, target) in self.bodies() {
            if other == walker || target.is_gone() || known.contains(&other) {
                continue;
            }
            // `sub_5767A0(ходок, тело)` — ходок считает его врагом; для команды 4 это тот же
            // вопрос, что [`Self::icon_frame`] задаёт своей колонкой врагов.
            let hostile = if squad_watch {
                self.is_hostile_to_player(other)
            } else {
                self.hostile_between(walker, other)
            };
            if !hostile {
                continue;
            }
            let sees = if squad_watch {
                self.bodies()
                    .filter(|&(member, placement)| {
                        member != walker
                            && placement.team == squad::PLAYER_TEAM
                            && !placement.is_gone()
                    })
                    .any(|(member, _)| self.walk_eye_sees(member, (other, target), grid))
                    || self
                        .live_spectator(walker, live_position, live_facing_degrees)
                        .is_some_and(|spectator| {
                            self.walk_eye_trace_sees(
                                &spectator,
                                walker,
                                live_hex,
                                live_position,
                                (other, target),
                                grid,
                            )
                        })
            } else {
                self.live_spectator(walker, live_position, live_facing_degrees)
                    .is_some_and(|spectator| {
                        self.walk_eye_trace_sees(
                            &spectator,
                            walker,
                            live_hex,
                            live_position,
                            (other, target),
                            grid,
                        )
                    })
            };
            if sees {
                spotted.push(other);
            }
        }
        spotted.sort_unstable();
        spotted
    }

    /// [`Self::hostiles_in_sight_of_walk`]'s one-eye helper for a STANDING squad member: the
    /// placement's own spectator, hex and eye — [`Self::visible_targets`]' question, asked
    /// against one target.
    pub(in crate::level::scene) fn walk_eye_sees(
        &self,
        observer: usize,
        target: (usize, &PopulationPlacement),
        grid: &SealedGrid,
    ) -> bool {
        let Some(spectator) = self.spectator_of(observer) else {
            return false;
        };
        let observer_placement = self.body(observer);
        let observer_eye = [
            observer_placement.position[0],
            observer_placement.position[1],
            vision::eye_height(
                observer_placement.position[2],
                observer_placement.stance.is_crouching(),
            ),
        ];
        vision::body_visible_occluders(
            &spectator,
            observer_eye,
            target.1.position,
            target.1.stance.is_crouching(),
            grid,
            observer_placement.hex,
            target.1.hex,
            // Line of sight asks the vision query's OWN trace (its mask keeps the
            // upper-floor/roof-cap and transparent faces this gameplay trace drops).
            Some(&self.vision_world_trace),
            // KDR-107-двери: живые двери — вторая стадия того же запроса оригинала
            // ([ДИЗ sub_427D40]), открытая створка луч пропускает.
            &mut |from, to| self.door_vision_occluded(from, to),
        )
    }

    /// The same for the WALKING observer: [`vision::Spectator`] rebuilt off its load-time sight
    /// snapshot but its LIVE position and facing, the trace running from the live eye.
    pub(in crate::level::scene) fn walk_eye_trace_sees(
        &self,
        spectator: &vision::Spectator,
        walker: usize,
        live_hex: usize,
        live_position: Vec3,
        target: (usize, &PopulationPlacement),
        grid: &SealedGrid,
    ) -> bool {
        let walker_placement = self.body(walker);
        let observer_eye = [
            live_position[0],
            live_position[1],
            vision::eye_height(live_position[2], walker_placement.stance.is_crouching()),
        ];
        vision::body_visible_occluders(
            spectator,
            observer_eye,
            target.1.position,
            target.1.stance.is_crouching(),
            grid,
            live_hex,
            target.1.hex,
            // The vision query's own trace, same as `walk_eye_sees`.
            Some(&self.vision_world_trace),
            // KDR-107-двери: живые двери, как у `walk_eye_sees`.
            &mut |from, to| self.door_vision_occluded(from, to),
        )
    }

    /// [`Self::spectator_of`] with the eye and facing handed in — the one shape the walker's own
    /// live spot needs ([`Self::spectator_of`] itself reads the placement, which mid-walk still
    /// stands on the route's first hex).
    pub(in crate::level::scene) fn live_spectator(
        &self,
        index: usize,
        live_position: Vec3,
        live_facing_degrees: f32,
    ) -> Option<vision::Spectator> {
        let placement = self.try_body(index)?;
        let (sight_radius, sight_angle) = placement.sight?;
        let eye_xy = [live_position[0], live_position[1]];
        match placement.section {
            Section::People => Some(vision::Spectator::for_person(
                eye_xy,
                live_facing_degrees.to_radians(),
                sight_radius,
                sight_angle,
            )),
            Section::Vehicles => Some(vision::Spectator::for_tech(
                eye_xy,
                live_facing_degrees.to_radians(),
                sight_radius,
                sight_angle,
            )),
            Section::Traders => None,
        }
    }

    /// The interruption itself — what `sub_5BB8B0`/`sub_5BBA40` do on the chain's
    /// slot-2 refusal: the body RE-ATTACHES to the hex it is standing on (`sub_55CD10`; here its
    /// own live spot, exact hex centre — the gate runs at the instant a milestone was crossed),
    /// the activity closes and the route dies with it. Movement points already spent stay spent,
    /// the balance never being refunded (`sub_5BBA40`'s note); what the route's remaining hexes
    /// would have cost is never billed. The enemy icon lights the same frame: the parked body's
    /// placement now carries the detection hex, and [`Self::icon_frame`] answers from live data.
    pub(in crate::level::scene) fn interrupt_walk_at_hex(
        &mut self,
        walker: usize,
        enemy: usize,
        hex: usize,
    ) {
        // п.2-бис: снимается ходьба ИМЕННО ЭТОГО ходока — пер-тельный слот.
        let Some(slot) = self
            .active_movements
            .iter()
            .position(|active| active.index == walker)
        else {
            return;
        };
        let active = self.active_movements.remove(slot);
        // Обрыв ходьбы замеченным врагом — ТОЖЕ завершение активности
        // (`sub_5BB8B0`/`sub_5BBA40` закрывают её на отказе, слот 1 срабатывает с `a3 == 0`):
        // штраф по вошедшим НА МОМЕНТ ОБРЫВА гексам, ровно один раз.
        if active.run_accuracy {
            let entered = active.body.hexes_traveled();
            self.apply_run_accuracy_fall(walker, entered);
        }
        let final_position = active.body.position();
        let final_facing = active.body.facing();
        let enemy_name = self
            .try_body(enemy)
            .map(|placement| placement.sys_name.clone())
            .unwrap_or_else(|| "?".to_owned());
        let name = self
            .try_body(walker)
            .map(|placement| placement.display_name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| {
                self.try_body(walker)
                    .map(|placement| placement.sys_name.clone())
                    .unwrap_or_else(|| "?".to_owned())
            });
        // [ДАН str_res.txt `enemy_spotted` = "%s: обнаружен враг!!!"], [ДИЗ sub_5C0FF0: ветка
        // режима 2 → `sub_56E350`] — только у слова игрока (бит `0x8000`).
        if active.spot_message {
            let line = str_res::format1(self.strings.get("enemy_spotted"), &name);
            self.post_message(line);
        }
        eprintln!(
            "kdr level {}: walk interrupted at hex {hex}: new enemy spotted \
             (body #{walker} {:?} -> #{enemy} {enemy_name:?}, route dropped)",
            self.level_name,
            self.try_body(walker).map_or("?", |p| p.sys_name.as_str()),
        );
        self.note_trace(
            "enemy_spotted",
            Some(walker),
            Some(enemy),
            format!("hex={hex} name={enemy_name:?}"),
        );
        // `[ДИЗ sub_5C0F20` -> `sub_5AEB10(5, &enemy)]` — замечение ДОХОДИТ до узла
        // ходока (код 5, «увидел нового врага»), и его thinkAttack переснимает ход
        // (фаза 1: цель → огневая позиция → разворот → выстрел, в том же своём ходе). Здесь
        // пишется только пара (ходок, враг); доставляет её стороне шов
        // [`AiWorld::take_walk_interrupt`]. Вторая половина оригинального момента —
        // реакционный выстрел (код 4 у узла ходока + ShootActivity `0x17087` со стороны
        // реактора, `sub_5C0030` -> `sub_5BFE50`) — перенесена очередь открывается
        // в [`Self::interrupt_walk_on_new_enemy`] и доигрывается насосом ходьбы
        // ([`Self::advance_walk_reaction`]); delivery КОДА 4 узлу ходока остаётся долгом
        // волны D1 (писателей кода 4 в порту нет — см. доку `Interrupt`).
        //
        // Только НЕ игровая команда: у тела игрока узла нет (`PanicPlayerImp` не управляет им),
        // а номер тела после смерти переиспользуется — устаревшее замечание могло бы достаться
        // чужому компьютерному телу. (`sub_5C0F20` пишет в узел, которого у ходока-игрока нет.)
        if self
            .try_body(walker)
            .and_then(|placement| turn::side_of_team(&placement.team))
            .is_some_and(|side| side != turn::Side::Player)
        {
            self.walk_sighting_interrupts.insert(walker, enemy);
        }
        // Хвост тот же, что у прибытия: трасса, стоп-кадр, позиция/разворот, слои, боевой
        // режим, отложенные подходы («снимается всегда, дошёл боец или нет»).
        self.halt_walk_at_hex(walker, hex, final_position, final_facing);
    }

    /// Слот 1 `DecAccuracyDrv` (`sub_5C0720`), зовётся на
    /// завершении активности движения (`a3 == 0`), контракт §2.1:
    ///
    /// ```text
    /// d = min(trunc((счётчик-1) * accuracy_fall_factor), эффективная_точность)
    /// sub_518C80(A, -d)      -- канал точности: боевые ограничения + событие 0xF
    /// sub_514120(H, d)       -- если d > 0: долг H[68] += d (сумма для восстановления)
    /// отцепить ссылку на тело -- повторное завершение не штрафует второй раз
    /// ```
    ///
    /// Счётчик — ВЫЗОВЫ слота 2 (`sub_5C0700`), по одному на ВОШЕДШИЙ гекс: не метры, не
    /// секунды и не «просто включённый бег» (см. [`Self::set_gait`], она ничего не списывает).
    /// В порте канал `A[10]` живёт суммой [`PopulationPlacement::effective_accuracy`], а долг
    /// — её же слагаемым [`PopulationPlacement::run_accuracy_debt`], так что одно вычитание
    /// здесь само опускает канал, который читают и выстрел, и лист. Отцепление ссылки
    /// воспроизведено тем, что `run_accuracy` снимается с активности ОДИН раз, перед её
    /// сбросом (штатный финиш и обрыв — оба пути выше).
    pub(in crate::level::scene) fn apply_run_accuracy_fall(
        &mut self,
        walker: usize,
        entered_hexes: u32,
    ) {
        let Some(factor) = self.unit_inv.map(|inv| inv.accuracy_fall_factor) else {
            return;
        };
        let Some(placement) = self.try_body_mut(walker) else {
            return;
        };
        // `(счётчик - 1)`: первый вход гекса бесплатен; `trunc` — тот же `cvttss2si`.
        let raw = (entered_hexes.max(1) - 1) as f32 * factor;
        let effective = placement.effective_accuracy() as i32;
        let fall = (raw.trunc() as i32).min(effective).max(0);
        placement.run_accuracy_debt += fall;
        let debt = placement.run_accuracy_debt;
        self.note_trace(
            "run_accuracy_fall",
            Some(walker),
            None,
            format!("hexes={entered_hexes} fell={fall} debt={debt}"),
        );
    }

    /// «доехал и встал» перед не-давимым телом: общий хвост обрыва ходьбы —
    /// тот же финиш, что у [`Self::interrupt_walk_at_hex`], без чужих сообщений. `PassDrv`
    /// (`sub_5BF570`) отвечает «нельзя» — активность завершается штатно, тело остаётся там,
    /// где его застал отказ.
    pub(in crate::level::scene) fn halt_walk_at_hex(
        &mut self,
        walker: usize,
        hex: usize,
        position: Vec3,
        facing: f32,
    ) {
        let final_position = position.to_array();
        self.note_trace(
            "walk_end",
            Some(walker),
            None,
            format!(
                "hex={hex} ({:.1},{:.1})",
                final_position[0], final_position[1]
            ),
        );
        self.just_stopped_movements.push(walker);
        if let Some(placement) = self.try_body_mut(walker) {
            placement.position = final_position;
            placement.hex = hex;
        }
        // (G5): принудительная остановка — тоже финиш активности; на
        // пустом балансе это тот же код `7` (см. прибытие в advance_active_movement).
        if self
            .try_body(walker)
            .is_some_and(|placement| placement.current_mp.unwrap_or(0) <= 0)
            && self
                .try_body(walker)
                .and_then(|placement| turn::side_of_team(&placement.team))
                .is_some_and(|side| side != turn::Side::Player)
        {
            self.move_point_interruptions.insert(walker);
        }
        // Прерванная ходьба носителя — пассажиры остаются там, где он встал.
        self.carry_riders_to(walker, Some(hex), position);
        self.set_body_facing(walker, facing);
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        self.refresh_combat_mode();
        if self
            .pending_use
            .is_some_and(|pending| pending.actor == walker)
        {
            let pending = self.pending_use.take().expect("checked above");
            self.finish_use_approach(pending);
        }
        if self
            .pending_hack
            .is_some_and(|pending| pending.actor == walker)
        {
            let pending = self.pending_hack.take().expect("checked above");
            self.finish_hack_approach(pending);
        }
        // То же для посадки — снимается всегда, дошёл пассажир или нет.
        if self
            .pending_shipment
            .is_some_and(|pending| pending.passenger == walker)
        {
            let pending = self.pending_shipment.take().expect("checked above");
            self.finish_shipment_approach(pending);
        }
        // То же место для вскрытия объекта: `sub_56AE20` состояние `2` -> слот 2
        // `sub_567E20` (`Self::finish_object_use`). Снимается всегда, дошёл боец или нет, --
        // один клик даёт ровно одну попытку.
        if self
            .pending_object_use
            .as_ref()
            .is_some_and(|pending| pending.actor == walker)
        {
            let pending = self.pending_object_use.take().expect("checked above");
            let (landed, storebox_opened) = self.finish_object_use(pending.clone());
            if storebox_opened {
                self.open_storebox_window(&pending.name);
            }
            if !landed {
                eprintln!(
                    "kdr level {}: the object use at hex {} did not land -- the actor never \
                     reached the goal, slot 2 (sub_567E20) never ran, nothing opens",
                    self.level_name, pending.goal_hex
                );
            }
        }
        // То же место для полки трупа: снятие всегда, тихая отмена при недоходе.
        if self
            .pending_corpse_use
            .as_ref()
            .is_some_and(|pending| pending.actor == walker)
        {
            let pending = self.pending_corpse_use.take().expect("checked above");
            if self.try_body(pending.actor).map(|body| body.hex) != Some(pending.goal_hex) {
                eprintln!(
                    "kdr level {}: walk to the corpse shelf at hex {} interrupted -- the shelf \
                     never opens (one click, one attempt)",
                    self.level_name, pending.goal_hex
                );
            }
        }
    }
}
