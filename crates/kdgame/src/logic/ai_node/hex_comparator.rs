//! Выбор клетки для узлов: `HexComparator`, радиусы хода и подбор кандидатов.

// M12: WHERE a leaf stands to shoot from -- the shared `*HexComparator` pipeline

/// M12: the radius of the candidate square a `FixedEnemyNode` is given, in cells.
///
/// PROVED BY DISASSEMBLER twice over, in the CONSTRUCTOR `sub_59C760` and again in the
/// deserialiser `sub_59CAC0`, so a node built with the level and a node read out of a save get the
/// same disc:
///
/// ```asm
/// ; sub_59C760, FixedEnemyNode::ctor
/// 0x0059c898  mov  eax, [ebx + 0x18]     ; node+24 = the body's entity id
/// 0x0059c8a4  call 0x5b5370              ; ...its CURRENT cell
/// 0x0059c8ae  lea  esi, [ebx + 0x2c]     ; node+44 <- that cell = the POST
/// 0x0059c8cd  lea  eax, [ebx + 0x4c]     ; node+76 = the candidate vector
/// 0x0059c8d1  push 0xa                   ; radius = 10, a real immediate
/// 0x0059c8d4  call 0x5b47d0
///
/// ; sub_59CAC0, the LOAD branch
/// 0x0059cc44  lea  ebx, [edi + 0x2c]     ; &node[+44] -- the post cell (x, y)
/// 0x0059ccb5  lea  eax, [edi + 0x4c]     ; &node[+76] -- the cached candidate list
/// 0x0059ccb8  push eax
/// 0x0059ccb9  push 0xa                   ; the same radius
/// 0x0059ccbb  push ebx
/// 0x0059ccc3  call 0x5b47d0
/// ```
///
/// So the set a fixed body may ever stand on is fixed ONCE, around its POST, and never recomputed:
/// every `thinkBase`/`thinkAttack` pass re-filters this same list. That is the mechanical reason a
/// `fixed` body cannot wander -- not a rule in the comparator.
///
/// **And the POST is the cell the body stands on when its node is built**, which the constructor
/// quoted above settles: `sub_5B5370` is "which cell is this entity on". `level::scene`'s
/// `ai_reposition_route` used to call that an inference for want of a writer of `node+44`; the
/// writer is `0x0059c8ae`.
pub const POST_CANDIDATE_RADIUS: i32 = 10;

/// M12: `sub_5B47D0` -- the raw candidate cells, a disc around `center` of `radius`.
///
/// PROVED BY DISASSEMBLER via the body read whole (`0x5B47D0`, 199 bytes). Three things in it are
/// easy to get wrong and are reproduced literally:
///
/// * **the square is half-open**: `for (x = cx - r; x < cx + r; ++x)` and the same for `y`, so the
///   scan reaches `cx + r - 1` and NEVER `cx + r`. The disc is therefore lopsided by one cell on
///   the high side, which is the original's own asymmetry, not a rounding choice here;
/// * the admission test is a `sqrt` **TRUNCATED TO AN INTEGER FIRST**, `(int)sqrtf(dx*dx + dy*dy)
///   <= r` -- a DISC inside a square scan, not the Chebyshev square the loops suggest, but a disc
///   one whole cell fatter than `sqrt(..) <= r` would draw. PROVED BY DISASSEMBLER, and this is a
///   CORRECTION made 2026-08-09: the port used to compare
///   the float against the float, which quietly dropped every cell whose true distance lands in
///   `(r, r+1)`.
///
///   ```asm
///   0x005b4819  cvtdq2ps  xmm0, xmm0
///   0x005b481c  sqrtps    xmm0, xmm0
///   0x005b481f  cvttss2si eax, xmm0     ; <-- the truncation, in an INTEGER register
///   0x005b4823  cmp       eax, edx      ; edx = r
///   0x005b4825  jg        0x5b4872      ; keep while trunc(sqrt(d2)) <= r
///   ```
/// * **passability is not consulted at all.** The only other test is the map bounds. Whether a cell
///   can be stood on or walked to is decided later, by [`keep_reachable`].
///
/// The emission order is x-major ascending then y ascending, which matters because
/// [`pick_best`] keeps the FIRST element as its initial best and ties therefore resolve by scan
/// order.
#[must_use]
pub fn candidate_disc(
    center: (i32, i32),
    radius: i32,
    width: usize,
    height: usize,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if radius <= 0 {
        return out;
    }
    #[expect(
        clippy::cast_possible_wrap,
        reason = "grid dimensions are file-bounded (57x77 on the largest shipped map)"
    )]
    let (width, height) = (width as i32, height as i32);
    for x in (center.0 - radius)..(center.0 + radius) {
        for y in (center.1 - radius)..(center.1 + radius) {
            let (dx, dy) = (center.0 - x, center.1 - y);
            #[expect(
                clippy::cast_precision_loss,
                reason = "the engine's own `(float)(dx*dx + dy*dy)` before `sqrtps`"
            )]
            let root = ((dx * dx + dy * dy) as f32).sqrt();
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the engine's own `cvttss2si` at 0x5B481F -- the truncation IS the rule"
            )]
            let far = root as i32;
            if far <= radius && x >= 0 && x < width && y >= 0 && y < height {
                #[expect(
                    clippy::cast_sign_loss,
                    reason = "both are bounds-checked non-negative in the same condition"
                )]
                out.push((x as usize, y as usize));
            }
        }
    }
    out
}

/// Аудит §2.2: `sub_530FD0` —
/// «половина маршрута», конкретная операция над представлением пути, а не `resize(floor(n/2))`.
///
/// ```text
/// sub_530FD0(&route, begin, begin + floor(n/2)):  erase ГОЛОВЫ вектора, остаётся ceil(n/2)
/// ```
///
/// # Какая половина и куда — решает порядок хранения
///
/// Вызывающий (`Assault::thinkAttack`, «подойдем поближе», interrupt `1`) стирает первую
/// половину ЗАПИСЕЙ ВЕКТОРА. У оригинала построитель пути кладёт в вектор путь
/// **target-first** — это не догадка порта, а порядок, зафиксированный при переносе
/// `PassField::path_to` (`crate::logic::path::PassField::path_to`: «Built target-first (the
/// original's own order), reversed once at the end»). Значит голова вектора — сторона ЦЕЛИ,
/// erase сносит дальнюю от тела половину маршрута, и остаётся ближняя `ceil(n/2)` клеток,
/// связанная с телом: «закрывает полдистанции за ход», идя по СВОИМ клеткам, а не телепортом
/// через первую половину.
///
/// У порта путь хранится в движковом порядке (первый шаг — сосед тела,
/// `path_to` развёрнут при выдаче), поэтому та же операция — оставить первые `ceil(n/2)`
/// шагов: `truncate(n - n/2)`. Приёмка аудита: пути длиной 1..5 — оставшиеся клетки и
/// направление (всегда К цели, последняя клетка — середина исходного маршрута, `n = 1` не
/// режется вовсе).
#[must_use]
pub fn half_route(path: &[usize]) -> Vec<usize> {
    let keep = path.len() - path.len() / 2;
    path[..keep].to_vec()
}

/// M12 (P1-17): `sub_527720` -- an ANGLE priced in move points, WITHOUT the fold
/// [`super::movepoints::turn_cost`] applies.
///
/// PROVED BY DISASSEMBLER, `0x527720`-`0x52775A`, read whole (12 instructions):
///
/// ```asm
/// 0x00527726  movss     xmm0, [ebp + 8]        ; the angle, in radians
/// 0x0052772b  divss     xmm0, [0x703f64]       ; / turn_threshold_radians
/// 0x00527736  cvtps2pd  xmm0, xmm0
/// 0x0052773e  call      [0x6812b8]             ; ceil, in DOUBLE
/// 0x0052774c  cvtpd2ps  xmm0, xmm0
/// 0x00527753  cvttss2si eax, xmm0
/// ```
///
/// # ⚠️ This is NOT [`super::movepoints::turn_cost`], and the difference is the whole point
///
/// `turn_cost` is `sub_527848`, which `fmod`s by `2pi` and folds anything over `pi` back down --
/// so asking IT for a full circle answers `0`, because turning all the way round and not turning at
/// all end up facing the same way. `sub_527720` has neither step: it is a bare `ceil(a / threshold)`
/// and is what `sub_59FD00` calls with a literal `2*pi` to reserve the price of a FULL SWEEP.
/// Reusing `turn_cost` here would silently reserve nothing.
///
/// The `f64` round trip is dropped deliberately and it changes nothing: `f32 -> f64` is exact, and
/// `ceil` of a value this small is an integer that survives the narrowing -- the same argument
/// `turn_cost`'s own doc makes, where it is checked against a golden table.
#[must_use]
pub fn angle_mp(angle: f32, turn_threshold_radians: f32) -> i32 {
    if turn_threshold_radians <= 0.0 {
        // The original divides by zero here and lets `cvttss2si` answer with the x86 "integer
        // indefinite" pattern; `movepoints::turn_cost` carries the same knowing divergence and the
        // same reason (the shipped file says `90.0`, so no live body reaches it).
        return 0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the engine's own `cvttss2si` on a `ceil` result"
    )]
    let mp = (angle / turn_threshold_radians).ceil() as i32;
    mp
}

/// M12 (P1-17): `sub_5B56C0` -- move points turned into a RADIUS IN HEXES, by plain signed
/// division.
///
/// PROVED BY DISASSEMBLER, `0x5B56C0`-`0x5B5734`, read whole. **There is no radius constant
/// anywhere in it** -- not one immediate operand in the body:
///
/// ```asm
/// 0x005b56c7  cmp   edi, 1              ; mp < 1 -> return 0, before anything else
/// 0x005b56eb  call  [eax + 0x14]        ; the entity's PERSON...
/// 0x005b570f  call  [eax + 0x1c]        ; ...or, failing that, its VEHICLE
/// 0x005b56fb  call  0x516510            ; the price of ONE hex, the same snapshot a walk debits
/// 0x005b5704  cdq
/// 0x005b5706  idiv  ecx                 ; SIGNED division, truncating toward zero
/// ```
///
/// So this is [`super::movepoints::hex_budget`]'s own arithmetic with an explicitly supplied
/// balance instead of the live one -- `sub_581A90` and `sub_5B56C0` divide by the identical
/// `sub_516510`. What made the patrol candidate set look undecodable for two recon passes was not
/// this function; it was WHICH balance its caller passes (see [`walk_candidate_radius`]).
///
/// Returns `0` for a zero hex price rather than faulting the way `idiv` would.
#[must_use]
pub const fn mp_radius_hexes(mp: i32, mp_per_hex: i32) -> i32 {
    if mp < 1 || mp_per_hex == 0 {
        return 0;
    }
    mp / mp_per_hex
}

/// The answer of [`walk_candidate_radius`]: how wide the disc is, and whether a shot is still paid
/// for inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkRadius {
    /// The radius handed to [`candidate_disc`]. `<= 0` means the engine builds no disc at all and
    /// the body chooses no cell this turn -- `sub_59FD00`'s `test eax, eax / je` at `0x59FE0D`.
    pub radius: i32,
    /// `sub_59FD00`'s `[ebp-0x1d]`: `true` while the reserve for one shot is still held back,
    /// `false` after the ladder ran out and the reserve was handed back to walk with.
    pub shot_reserved: bool,
}

/// M12 (P1-17): the RESERVE the combat nodes hold back before they turn move points into a walking
/// radius -- `sub_59FD00`'s prologue and its fire-mode ladder.
///
/// PROVED BY DISASSEMBLER, `0x59FD00`-`0x59FDFE`, read in instructions:
///
/// ```asm
/// 0x0059fd3e  mov  [ebp-0x18], 2               ; the ladder's tail: modes 2 then 1...
/// 0x0059fd45  mov  [ebp-0x14], 1               ; ...after the opening mode 0
/// 0x0059fd4c  call 0x5b5280                    ; esi = the body's move points
/// 0x0059fd57  call 0x5b55b0                    ; [ebp-0x24] = one shot, in mode 0
/// 0x0059fd62  mov  dword ptr [esp], 0x40c90fdb ; 6.28318548f = 2*pi   -- READ AS BYTES
/// 0x0059fd69  call 0x527720                    ; a FULL sweep, priced in MP
/// 0x0059fd6e  mov  ecx, [0x703ea4]             ; mps_for_pose_change
/// 0x0059fd74  add  ecx, [ebp-0x24]             ; + the shot
/// 0x0059fd77  sub  esi, eax                    ; MP -= the sweep
/// 0x0059fd79  sub  esi, ecx                    ; MP -= (shot + pose change)
/// 0x0059fd83  call 0x5b56c0                    ; radius = what is LEFT / the price of a hex
/// 0x0059fd8b  test eax, eax / jg 0x59fdfe      ; positive -> the ladder is skipped entirely
/// ```
///
/// **This is the whole finding of `docs/audit/recon-patrol-radius.md`**, and it is what closes the
/// measured `specops` regression: wiring [`HexComparator::patrol_prefers`] onto an unreserved
/// `MP / mp_per_hex` gave a patrolling body a radius big enough to leave the fight, because out of
/// weapon range that predicate prefers the cell FARTHEST from the target. The engine never hands it
/// that much room.
///
/// On the shipped data the fixed part of the reserve is **15 MP**: `turn_angle_for_1mp = 90`, which
/// the loader multiplies by `pi/360` (NOT `pi/180`) into `pi/4`, so `2*pi / (pi/4)` is exactly
/// `8.0` in `f32` and `ceil` leaves `8`; plus `mps_for_pose_change = 7`. **That `8` is a
/// consequence of the DATA, not of the image** -- the built-in default at `0x703F64` is
/// `0x3FC90FDA`, one ULP below `pi/2`, and would have given `ceil 5`. Hence the threshold is a
/// parameter here and nothing is hardcoded.
///
/// # The ladder
///
/// While the radius comes out non-positive the node buys a CHEAPER shot: modes `0` -> `2` -> `1`
/// (`sub_537EF0` divides `mp_to_shot` by `autoshot_mps_factor` for `2` and `snapshot_mps_factor`
/// for `1`). Each rung hands the previous reserve back before subtracting the new one
/// (`0x59FDC1 add esi, [ebp-0x24]`). If all three rungs fail, the shot reserve is dropped outright
/// (`0x59FDF7`) and [`WalkRadius::shot_reserved`] records it, exactly as the engine's `[ebp-0x1d]`
/// does.
///
/// ⚠️ **UNRESOLVED, and the one gate not reproduced:** the loop head re-tests
/// `sub_527160(bodyEntity, targetPoint)` (`0x59FDAC`) and BREAKS OUT of the ladder when it answers
/// non-zero. `sub_527160` is a distance-vs-`damage_falloff` predicate of the same family as
/// `sub_527130` (it loads the cartridge's `+136` at `0x5271FE`) but has not been read to its end,
/// so it is left out rather than guessed. The consequence is bounded and stated: without it the
/// ladder always runs to exhaustion, so this can only price the reserve LOWER than the engine
/// does -- never higher -- and the difference is at most one shot.
///
/// `shot_mp` is the price of one shot on each rung, in the ladder's own order (`mode 0`, `mode 2`,
/// `mode 1`).
#[must_use]
pub fn walk_candidate_radius(
    mp: i32,
    full_turn_mp: i32,
    mps_for_pose_change: i32,
    shot_mp: [i32; 3],
    mp_per_hex: i32,
) -> WalkRadius {
    let mut reserve = shot_mp[0];
    let mut left = mp - full_turn_mp - (mps_for_pose_change + reserve);
    let mut radius = mp_radius_hexes(left, mp_per_hex);
    let mut rung = 0usize;
    while radius <= 0 && rung < 2 {
        // `0x59FDC1 add esi, [ebp-0x24]` -- the PREVIOUS rung's reserve comes back first.
        left += reserve;
        rung += 1;
        reserve = shot_mp[rung];
        left -= reserve;
        radius = mp_radius_hexes(left, mp_per_hex);
    }
    if rung == 2 && radius <= 0 {
        // `0x59FDF7 add esi, [ebp-0x24]` / `0x59FDFA mov byte ptr [ebp-0x1d], 0` -- walk with the
        // whole budget and no shot held back at all.
        left += reserve;
        return WalkRadius {
            radius: mp_radius_hexes(left, mp_per_hex),
            shot_reserved: false,
        };
    }
    WalkRadius {
        radius,
        shot_reserved: true,
    }
}

/// M12: `sub_5B54F0` -- keep only the cells the body can actually get to.
///
/// PROVED BY DISASSEMBLER for the two tests, and the first one is a correction of an earlier
/// reading in this project. The filter keeps a cell when
///
/// ```text
/// basis[56*idx + 12] != -1  &&  (strict == 0 || basis[56*idx + 52] == 0)
/// ```
///
/// **`+12` is the PASS-FIELD DISTANCE, not a floor index.** `sub_55A080` (the wave that
/// `sub_55C270` runs, i.e. this port's [`super::path::PassField`]) opens by writing `-1` into
/// `+12` of every cell and then writes `0` into `+12` of the start cell
/// (`00559D30_sub_559D30.c:56`/`:80` and `0055A080_sub_55A080.c:44`/`:68`). Every call site of this
/// filter runs `sub_55C270(entity, 0, 0, 0)` on the line before, so the test reads "this cell is
/// in the wave the body just flooded" -- i.e. REACHABLE THIS TURN. `docs/audit/recon-hex-comparators.md`
/// records `+12` as "валидный этаж/пол"; that is wrong, and the cell record's real shape is
/// `+0/+4/+8` world point, `+12` wave distance, `+16` property index plus one, `+20..+40` the six
/// edge costs, `+48` the occupant (`sub_55AC80`), `+44`/`+52` unread.
///
/// **`strict` is NOT reproduced and is deliberately a no-op.** Every observed call site passes `1`,
/// so the extra `+52 == 0` test IS active in the original -- but nothing in the corpus writes
/// `+52`, so what it means is unknown and guessing it would invent a rule. Said out loud rather
/// than silently dropped; the parameter is kept so the call sites still record which of them the
/// engine runs strictly.
#[must_use]
pub fn keep_reachable<F>(
    candidates: &[(usize, usize)],
    mut reachable: F,
    strict: bool,
) -> Vec<(usize, usize)>
where
    F: FnMut((usize, usize)) -> bool,
{
    let _ = strict;
    candidates
        .iter()
        .copied()
        .filter(|&cell| reachable(cell))
        .collect()
}

/// M12: `sub_5B48A0` -- the reducer, a hand-written `min_element`.
///
/// PROVED BY DISASSEMBLER (`0x5B48D0`-`0x5B492D`, the call site inside the loop): the predicate is
/// called `comp(this, &candidate[i], &best)` and **`true` means the candidate REPLACES the best**.
/// The initial best is `candidate[0]`, so an empty list has no winner at all (the engine writes
/// `(0, 0)`, which this reports as `None` rather than as the cell `(0, 0)` -- that cell is a real
/// one on every map and returning it would silently send bodies to the map corner).
#[must_use]
pub fn pick_best<T, F>(candidates: &[T], mut better: F) -> Option<T>
where
    T: Copy,
    F: FnMut(T, T) -> bool,
{
    let mut best = *candidates.first()?;
    for &candidate in &candidates[1..] {
        if better(candidate, best) {
            best = candidate;
        }
    }
    Some(best)
}

/// M12: `sub_530F60` -- the distance every `*HexComparator` measures with.
///
/// PROVED BY DISASSEMBLER (`0x530F60`, 52 bytes, read whole):
///
/// ```asm
/// 0x00530f69  movss xmm0, [ecx + 4]     ; b.y
/// 0x00530f6e  movss xmm1, [ecx]         ; b.x
/// 0x00530f72  subss xmm0, [eax + 4]     ; -= a.y
/// 0x00530f77  subss xmm1, [eax]         ; -= a.x
/// 0x00530f83  addss xmm0, xmm1
/// 0x00530f87  sqrtps xmm0, xmm0
/// ```
///
/// **It is PLANAR.** Both operands are three-float points (a cell record's `+0/+4/+8`, a body's
/// world position), and the third component is never touched. A comparator therefore treats a body
/// on the gallery above as being exactly as far away as one on the floor below it.
#[must_use]
pub fn plane_distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    (dx * dx + dy * dy).sqrt()
}

/// M12: the distance `AssaultHexComparator` (`sub_5B31E0`) prefers to stop at.
///
/// PROVED BY DATA: the tail loads it from `0x68B200`, and the four bytes there are
/// `00 00 a0 40` = `5.0f`. A cell at or inside it always beats a cell outside it, and INSIDE it the
/// FARTHER cell wins -- so the value is a stand-off ring the body walks up to, not a target it
/// closes on. See [`HexComparator::assault_standoff`].
///
/// ⚠️ Not the same `5.0` as `AssaultNode`'s shot-at radius, which is a different dword
/// (`0x697C18`) that happens to hold the same bytes.
pub const ASSAULT_STANDOFF: f32 = 5.0;

/// M12 (P1-17): `ai[+416]` -- the fraction of a shot's full damage `AssaultHexComparator` insists
/// on still having left at the cell it picks.
///
/// **`ai[+416]` is `people.txt`'s `ai_min_damage`, divided by 100 -- read, not inferred.**
/// `sub_5193A0` (the `people.txt` row reader) writes the built-in default with
/// `0x005195CF mov dword ptr [ebx + 0x1a0], 0x42480000` (`= 50.0f`, an integer immediate, so not
/// one of the float constants Hex-Rays lies about), overwrites it from the file only when the
/// column exists (`0051B8D0_sub_51B8D0.c:821` resolves the literal `"ai_min_damage"` into
/// `dword_703144`, and the parse is guarded by `if (dword_703144 != 0)`), and finally scales the
/// field at `0x0051A5C7 mulss xmm0, [0x6822EC]`, whose four bytes are `0a d7 23 3c` = `f32(0.01)`.
///
/// ⚠️ **Доказано данными: the shipped `people.txt` has NO `ai_*` column at all** (24 columns, none
/// of them `ai_min_damage`), so `dword_703144` stays zero, the parse is skipped and **every body in
/// the shipped game runs on this default**. `50.0 * f32(0.01)` is exactly `0.5f`. That is why this
/// is a constant here rather than a column of [`super::people`]: adding the column would model a
/// value no shipped row can supply.
///
/// Its sibling `ai[+420]` (default `70`, `0x005195D9 mov dword ptr [ebx + 0x1a4], 0x46`, column
/// `ai_min_accuracy`) belongs to key K3, which is deliberately not reproduced -- see
/// [`HexComparator::assault_prefers`].
pub const AI_MIN_DAMAGE_DEFAULT: f32 = 0.5;

/// хвост: `ai[+420]` — минимальная точность (в ПРОЦЕНТАХ), ниже
/// которой `sub_5B6130` объявляет позицию негодной (ключ K3). Тот же метод доказательства,
/// что у [`AI_MIN_DAMAGE_DEFAULT`]: встроенный дефолт пишется целочисленным
/// `0x005195D9 mov dword ptr [ebx + 0x1a4], 0x46` (= 70), колонка `ai_min_accuracy`
/// парсером `sub_51B8D0` при наличии; **на поставленном `people.txt` колонок `ai_*` нет**,
/// поэтому каждое тело игры живёт на этом дефолте. Сравнение в `5B6130` — целочисленное:
/// `sub_527930(...) < ai[+420] → false` (шанс попадания в целых процентах против 70).
pub const AI_MIN_ACCURACY_DEFAULT: i32 = 70;

/// M12: which of the four `operator()` bodies to use. They share EVERYTHING else -- one constructor
/// (`sub_5B3110`), one candidate generator, one filter, one reducer -- so the class is the
/// predicate and nothing more.
///
/// This is the finding of `docs/audit/recon-hex-comparators.md` in one type: an AI class's WALKING
/// habit is not a state machine of its own, it is this one enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HexComparatorKind {
    /// `FixedHexComparator` (`sub_5B3880`, vtable installed by `sub_5B30F0`) -- **nearer to my own
    /// point wins**. See [`HexComparator::fixed_prefers`].
    Fixed,
    /// `PatrolHexComparator` (`sub_5B3C10`, vtable installed by `sub_5B31A0`) -- **farther wins, in
    /// both branches**. See [`HexComparator::patrol_prefers`].
    ///
    /// Its candidate set is `sub_59FD00`'s: a [`candidate_disc`] around the body's CURRENT cell,
    /// with the radius of [`walk_candidate_radius`]. **The "angular arithmetic nobody has decoded"
    /// this doc used to warn about was a misreading** -- there is no angle in the set at all, only
    /// the `2*pi` handed to `sub_527720` to price a full sweep out of the walking budget
    Patrol,
    /// `AssaultHexComparator` (`sub_5B31E0`, vtable installed by `sub_5B30D0`) -- the two decided
    /// keys and then the stand-off at `5.0`. See [`HexComparator::assault_prefers`].
    Assault,
    /// `WalkingTechHexComparator` (`sub_5B4130`, vtable installed by `sub_5B31C0`) -- like
    /// [`Self::Fixed`], plus one branch it has not got. See
    /// [`HexComparator::walking_tech_prefers`].
    ///
    /// Its candidate set is the same [`walk_candidate_radius`] disc as [`Self::Patrol`]'s: six of
    /// the ten callers of `sub_5B56C0` (`sub_5A9000`…`sub_5AC340`) install `sub_5B31C0`, and
    /// `sub_5A5730` repeats `sub_59FD00`'s prologue byte for byte.
    WalkingTech,
}

/// M12 (P1-17): what `AssaultHexComparator` finds in the body's hands, which is what decides WHICH
/// of its keys can speak at all.
///
/// PROVED BY DISASSEMBLER (`sub_5B31E0`, `0x5B3305`-`0x5B34D5`): the class asks
/// `sub_516A10(container, 5)` for the hand slot and then `sub_4FB390` for its type. Type `1` is a
/// firearm and reaches key K2; type `4` is a grenade and reaches key K1; **anything else, an empty
/// hand, or a firearm with no cartridge, leaves every flag at the prologue's zero and falls
/// straight through to the `5.0` tail** (`0x5B3319 je 0x5B3645`). So [`Self::None`] is the
/// engine's own answer for those bodies, not a gap here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AssaultArmament {
    /// Empty hands, an item that is neither firearm nor grenade, or a firearm with nothing loaded.
    None,
    /// Type `1` with a cartridge in it -- key K2 decides, key K1 always ties (`0x5B3397`/`0x5B339B`
    /// write `1` into BOTH K1 slots).
    Firearm {
        /// `R` -- `item[+100] + cartridge[+100]`, the two `basic_damage` columns summed as ints.
        ///
        /// **`+100` IS `basic_damage`, and that is now read rather than inferred.** The recon
        /// report filed it as `[ВЫВ]` (counted back from the proven `+116` = `range`); it is
        /// `[ДИЗ]` as of this pass, on both tables and by the same method `range` was pinned with:
        /// `sub_542F90` resolves the literal `"basic_damage"` into the index pair
        /// `dword_7042AC`/`dword_7042B0` (`00542F90_sub_542F90.c:325`/`:330`), and `sub_5401D0`
        /// consumes exactly that pair at `0x005406A3` into `0x005406DA lea eax, [ebx + 0x64]` --
        /// `0x64` = `100`. The ammunition side matches: `sub_540CE0` resolves `"basic_damage"` into
        /// `dword_7041BC` and `sub_53DE10` stores it at `0x0053E081 lea eax, [esi + 0x64]`.
        /// `sub_537830` (the accessor the comparator calls) is one instruction,
        /// `0x00537830 lea eax, [ecx + 0x64]`.
        damage: i32,
        /// `W` -- the CARTRIDGE's `damage_falloff`, its `+136` as an `f32`.
        ///
        /// **The column name is read, not guessed:** `sub_540CE0` resolves the literal
        /// `"damage_falloff"` into `dword_704254`/`dword_704258`
        /// (`00540CE0_sub_540CE0.c:596`), and `sub_53DE10` consumes that pair at `0x0053E42A` into
        /// `0x0053E466 lea eax, [esi + 0x88]` (`0x88` = `136`) through the FLOAT extractor
        /// `[0x681844]` (`operator>>(float&)`), not the integer one at `[0x68195C]`. This closes
        /// `docs/audit/recon-assault-comparator-mid.md`'s open item "W -- колонка не названа".
        ///
        /// ⚠️ **Доказано данными: on the shipped `ammunition.txt` this is `0` for 58 of the 61
        /// rows.** Only `standart_shot` (`14`), `heavy_shot` (`21`) and `fiery_shot` (`21`) -- the
        /// shotgun shells -- carry a non-zero falloff, and `W == 0.0` forces both K2 flags to `1`
        /// (`0x5B3366 jnp 0x5B34BC`), i.e. a tie. So on the shipped data key K2 changes the chosen
        /// cell for shotgunners and for nobody else. That is the engine's balance, not a shortfall
        /// here, and it is the thing to look at first if this looks like it "does nothing".
        falloff: f32,
    },
    /// Type `4` -- key K1 decides, key K2 never gets a value of its own.
    Grenade {
        /// `sub_527CC0` -- `(float)(strength_base + strength_bonus) / grenade_distance_factor`,
        /// read whole at `0x527CC0`-`0x527CF4`. The shipped `unit_inv.txt` writes the divisor as
        /// `grenade_distance_factor 3.3` and comments it "максимальная дистанция броска гранаты =
        /// strength / GDF" in the file itself.
        throw_distance: f32,
    },
}

/// M12: one built `HexComparator` -- the state `sub_5B3110` snapshots and the predicate reads.
///
/// PROVED BY DISASSEMBLER for the fields (`sub_5B3110`, read whole): `+4` the owner's entity id,
/// `+8` the second entity's, `+12..+20` the owner's WORLD POINT and `+24..+32` the second
/// entity's, both taken through `sub_546990` **once, in the constructor**. The object lives for one
/// `think()` and is rebuilt next time, so neither point moves while the reducer runs -- a candidate
/// is never compared against a target that has since walked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HexComparator {
    pub(super) owner: [f32; 2],
    pub(super) target: [f32; 2],
    pub(super) range: f32,
    pub(super) armament: AssaultArmament,
    pub(super) damage_frac: f32,
    pub(super) damage_fall_off_factor: f32,
}

impl HexComparator {
    /// `sub_5B3110` plus the range block every `operator()` recomputes at its top.
    ///
    /// The assault keys are left disarmed ([`AssaultArmament::None`]), which is the engine's own
    /// behaviour for a body with nothing usable in its hands. A caller that knows the body's
    /// armament adds it with [`Self::with_armament`].
    #[must_use]
    pub fn new(owner: [f32; 2], target: [f32; 2], range: i32) -> Self {
        Self {
            owner,
            target,
            #[expect(
                clippy::cast_precision_loss,
                reason = "the engine's own `(float)v4` on an int range column"
            )]
            range: Self::effective_range(range) as f32,
            armament: AssaultArmament::None,
            damage_frac: AI_MIN_DAMAGE_DEFAULT,
            damage_fall_off_factor: crate::logic::unit_inv::DAMAGE_FALL_OFF_FACTOR_DEFAULT,
        }
    }

    /// Arm [`Self::assault_prefers`]'s two decided keys -- what `sub_5B31E0` reads out of the hand
    /// slot and out of `unit_inv.txt` on every single comparison.
    ///
    /// Separate from [`Self::new`] because the three other classes never look at any of it:
    /// `sub_5B3110` is one constructor shared by all four `operator()` bodies, and only the assault
    /// one reaches for the weapon.
    #[must_use]
    pub const fn with_armament(
        mut self,
        armament: AssaultArmament,
        damage_fall_off_factor: f32,
    ) -> Self {
        self.armament = armament;
        self.damage_fall_off_factor = damage_fall_off_factor;
        self
    }

    /// The `if (v4 > 1) --v4;` every one of the four bodies ends its range block with.
    ///
    /// A range of `0` or `1` is left alone; anything else loses exactly one. Split out because it
    /// is the one line of the range block that is shared by all four classes and is trivially
    /// mutable-testable (`>=` instead of `>` would change `1` into `0` and disarm every pistol).
    #[must_use]
    pub const fn effective_range(range: i32) -> i32 {
        if range > 1 {
            range - 1
        } else {
            range
        }
    }

    /// The range a PERSON's comparator computes, before [`Self::effective_range`].
    ///
    /// PROVED BY DISASSEMBLER (`sub_5B3880` head, `0x5B38DD`-`0x5B3912`):
    ///
    /// ```asm
    /// 0x005b38dd  cmp  eax, 1              ; item type == 1 (firearm)
    /// 0x005b38e0  jne  0x5b3914
    /// 0x005b38e4  call 0x538050            ; the cartridge loaded in it (item+24)
    /// 0x005b38e9  test eax, eax
    /// 0x005b38eb  je   0x5b3914            ; NO CARTRIDGE -> the range stays ZERO
    /// 0x005b38f6  call 0x537fb0            ; weapon row's `range`
    /// 0x005b390d  call 0x537fb0            ; cartridge row's `range`
    /// 0x005b3912  add  edi, eax
    /// ```
    ///
    /// Two facts worth keeping:
    ///
    /// * `sub_537FB0` returns `*(this + 29)`, i.e. the row's dword at `+116`, and `+116` is the
    ///   **`range`** column: `sub_5401D0` stores that column through the index pair
    ///   `dword_7042CC`/`dword_7042D0` into `[ebx + 0x74]` (`0x005407a7`), and `sub_542F90` resolves
    ///   that pair from the literal string `"range"` (`00542F90_sub_542F90.c:427`/`:436`). So this
    ///   is `weapons.txt`'s `range` plus `ammunition.txt`'s `range`, not an unknown field.
    /// * **An unloaded gun has range zero, and that is the engine's answer, not a gap here.** The
    ///   `je` above skips the whole sum. A body holding an empty weapon therefore rates every
    ///   candidate cell as out of range, which is reproduced rather than smoothed over.
    ///
    /// ⚠️ The type-`4` branch (a grenade: `v4 = (int)sub_527CC0(item)`, a different formula
    /// entirely) is NOT reproduced -- this port has no throw-range accessor -- so a body whose only
    /// armament is grenades comes through here as range zero.
    #[must_use]
    pub const fn person_range(weapon_range: i32, cartridge_range: Option<i32>) -> i32 {
        match cartridge_range {
            Some(cartridge) => weapon_range + cartridge,
            None => 0,
        }
    }

    /// `true` when `candidate` should replace `best` -- the one call the reducer
    /// ([`pick_best`], `sub_5B48A0`) makes, dispatched to the class's own `operator()`.
    #[must_use]
    pub fn prefers(&self, kind: HexComparatorKind, candidate: [f32; 2], best: [f32; 2]) -> bool {
        match kind {
            HexComparatorKind::Fixed => self.fixed_prefers(candidate, best),
            HexComparatorKind::Patrol => self.patrol_prefers(candidate, best),
            HexComparatorKind::Assault => self.assault_prefers(candidate, best),
            HexComparatorKind::WalkingTech => self.walking_tech_prefers(candidate, best),
        }
    }

    /// `FixedHexComparator::operator()` -- `sub_5B3880`, 784 bytes, read whole.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (range >= dc && db >  range) return true      // candidate can shoot, best cannot
    /// if (dc >  range && range >= db) return false     // best can shoot, candidate cannot
    /// return dist(best, OWNER) > dist(candidate, OWNER)
    /// ```
    ///
    /// The tie-break's direction is PROVED BY DISASSEMBLER at `0x5B3B80`
    /// (`comiss xmm0, [ebp+8]; seta al`, with `xmm0` the best's distance to the owner point and the
    /// stack slot the candidate's): `best > candidate` wins, so **the candidate that is NEARER to
    /// where the body was standing when the comparator was built wins**. That is the whole of
    /// "стационар не сходит с места" -- there is no separate rule for it anywhere else.
    ///
    /// Note both gates use `>=` against the range on one side and `>` on the other, so a candidate
    /// at EXACTLY `range` counts as able to shoot. Reproduced as written.
    #[must_use]
    pub fn fixed_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if self.range >= dc && db > self.range {
            return true;
        }
        if dc > self.range && self.range >= db {
            return false;
        }
        plane_distance(best, self.owner) > plane_distance(candidate, self.owner)
    }

    /// `PatrolHexComparator::operator()` -- `sub_5B3C10`, 1145 bytes, read whole.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (range >= dc && db >  range) return true      // in range beats out of range
    /// if (dc >  range && range >= db) return false
    /// if (dc <= range || db <= range)                  // ...i.e. BOTH in range by now
    ///     return dist(candidate, OWNER) >= dist(best, OWNER)
    /// return dc >= db                                  // both out of range: measured to the TARGET
    /// ```
    ///
    /// # The one thing that is easy to get exactly backwards
    ///
    /// **Both tails compare the candidate against the best, where [`Self::fixed_prefers`] compares
    /// the best against the candidate.** Transcribing either from Hex-Rays without looking at the
    /// operand order inverts one of them, and an inverted predicate still passes a formula test
    /// written from the same misreading. PROVED BY DISASSEMBLER, and the two stack slots are the
    /// scratch the body overwrote its own arguments with:
    ///
    /// ```asm
    /// ; both out of range -- the reference point is [esi+0x18] = this+24 = the TARGET
    /// 0x005b3f8a  mov  eax, [ebp + 8]      ; the CANDIDATE cell...
    /// 0x005b3fa8  fstp dword ptr [ebp + 8] ; ...its distance lands in [ebp+8]
    /// 0x005b3fc6  fstp dword ptr [ebp + 0xc]   ; the BEST's in [ebp+0xc]
    /// 0x005b3fd3  comiss xmm0, [ebp + 0xc] ; xmm0 = the CANDIDATE's
    /// 0x005b3fd9  setae al                 ; -> dist(candidate) >= dist(best)
    ///
    /// ; both in range -- the reference point is [esi+0xc] = this+12 = the OWNER
    /// 0x005b4079  comiss xmm0, [ebp + 0xc] ; same shape, same direction
    /// 0x005b407f  setae al
    /// ```
    ///
    /// against `FixedHexComparator`'s `0x5B3B80 comiss xmm0, [ebp+8]` / `seta`, where `xmm0` holds
    /// the BEST's distance. So a patrolling body prefers the cell FARTHER from where it was
    /// standing, and a fixed one the cell NEARER -- the same pipeline, opposite habits, which is
    /// the whole finding of `docs/audit/recon-hex-comparators.md`.
    ///
    /// ⚠️ `>=` and not `>`: with every candidate equidistant the LAST one scanned wins, where
    /// `fixed`'s strict `>` keeps the FIRST. Reproduced as written.
    #[must_use]
    pub fn patrol_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if self.range >= dc && db > self.range {
            return true;
        }
        if dc > self.range && self.range >= db {
            return false;
        }
        if dc <= self.range || db <= self.range {
            return plane_distance(candidate, self.owner) >= plane_distance(best, self.owner);
        }
        dc >= db
    }

    /// `WalkingTechHexComparator::operator()` -- `sub_5B4130`, 476 bytes, read whole.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (range >= dc && db >  range) return true
    /// if (dc >  range && range >= db) return false
    /// if (dc >  range && db >  range) return db > dc          // BOTH out of range: close in
    /// return dist(best, OWNER) > dist(candidate, OWNER)       // both in range: stay put
    /// ```
    ///
    /// The third branch is what `FixedHexComparator` has NOT got, and it is the whole difference
    /// between the two habits: with nowhere to shoot from, a walking vehicle pulls toward the
    /// target while a fixed guard huddles against its post. PROVED BY DISASSEMBLER:
    ///
    /// ```asm
    /// 0x005b4233  comiss xmm1, xmm0        ; xmm1 = dc, xmm0 = range
    /// 0x005b4236  jbe  0x5b424e            ; dc <= range -> the owner tail
    /// 0x005b4238  comiss xmm2, xmm0        ; xmm2 = db
    /// 0x005b423b  jbe  0x5b424e
    /// 0x005b423f  comiss xmm2, xmm1        ; both out of range...
    /// 0x005b4244  seta al                  ; ...-> db > dc, nearer to the TARGET wins
    /// ...
    /// 0x005b4296  movss xmm0, [edi + 0xc]  ; the tail's reference is this+12 = the OWNER
    /// 0x005b42e1  movss xmm0, [ebp + 0xc]  ; = dist(BEST, owner)
    /// 0x005b42eb  comiss xmm0, [ebp + 8]   ; vs dist(CANDIDATE, owner)
    /// 0x005b42f1  seta al                  ; -> best > candidate, NEARER wins (as `fixed`)
    /// ```
    ///
    /// ⚠️ **`range` here is NOT a weapon's.** This class never touches `sub_516A10(body, 5)` or the
    /// weapon tables at all: its `v4` is slot 7 of the entity (`sub_5B23E0` -> `sub_516690`, the
    /// `tech.txt` row this port already reads through
    /// [`crate::logic::people::TechInfo::as_weapon`]), and nothing in the corpus names that column.
    /// The caller supplies it -- `level::scene::GameScene::ai_weapon_range` -- and calling it a
    /// weapon range is the reading, not a proven name.
    #[must_use]
    pub fn walking_tech_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if self.range >= dc && db > self.range {
            return true;
        }
        if dc > self.range && self.range >= db {
            return false;
        }
        if dc > self.range && db > self.range {
            return db > dc;
        }
        plane_distance(best, self.owner) > plane_distance(candidate, self.owner)
    }

    /// The TAIL of `AssaultHexComparator::operator()` -- `sub_5B31E0`, the block at
    /// `0x5B3645`-`0x5B3695`, read in instructions.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    /// if (dc >  5.0 && db >  5.0) return db >  dc     // outside: come closer
    /// if (dc <= 5.0 && db <= 5.0) return db <= dc     // inside: back off
    /// return db > 5.0                                // one of each: the one inside 5.0 wins
    /// ```
    ///
    /// so the ideal cell is **as close to `5.0` as possible FROM BELOW** -- a stand-off, not a
    /// hug. PROVED BY DISASSEMBLER, including which operand is which (Hex-Rays fuses this body's
    /// two 32-bit arguments into one fake `__int64`, so the argument order cannot be read off the
    /// pseudocode at all):
    ///
    /// ```asm
    /// 0x005b3645  movss  xmm0, [0x68b200]  ; 00 00 a0 40 = 5.0f
    /// 0x005b364d  movss  xmm2, [ebp - 0xc] ; v52 = dist(CANDIDATE, target)
    /// 0x005b3655  movss  xmm1, [ebp + 8]   ; = dist(BEST, target)
    /// 0x005b3661  comiss xmm1, xmm2 / seta   ; both > 5.0  -> db > dc
    /// 0x005b367a  comiss xmm1, xmm2 / setbe  ; both <= 5.0 -> db <= dc
    /// 0x005b3689  comiss xmm1, xmm0 / seta   ; one of each -> db > 5.0
    /// ```
    ///
    /// # This is the TAIL, reached only when the keys in front of it tie
    ///
    /// `sub_5B31E0` is lexicographic and [`Self::assault_prefers`] is the whole body. This stays a
    /// separate function because it is the last resort of every path and because its own golden
    /// coverage was written against it directly.
    #[must_use]
    pub fn assault_standoff(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        if dc > ASSAULT_STANDOFF && db > ASSAULT_STANDOFF {
            return db > dc;
        }
        if dc <= ASSAULT_STANDOFF && db <= ASSAULT_STANDOFF {
            return db <= dc;
        }
        db > ASSAULT_STANDOFF
    }

    /// M12 (P1-17): `AssaultHexComparator::operator()` -- `sub_5B31E0` whole, `0x5B31E0`-`0x5B369A`,
    /// read in instructions.
    ///
    /// ```text
    /// dc = dist(candidate, TARGET);  db = dist(best, TARGET)
    ///
    /// // K1 -- a GRENADE only: "can I even reach from there"
    /// if grenade:
    ///     t = max(throw_distance - 1.0, 1.0)
    ///     if (t > dc) != (t > db) return t > dc
    ///     // otherwise both K2 flags end up equal, whichever way K1 went -> fall to the tail
    ///
    /// // K2 -- a FIREARM only: "is the shot still worth taking from there"
    /// if firearm && W != 0:
    ///     R   = weapon.basic_damage + cartridge.basic_damage
    ///     v(d)= R - d * W / damage_fall_off_factor          // sub_527130
    ///     thr = ai_min_damage * R                            // ai[+416], 0.5 on shipped data
    ///     if (v(dc) > thr) != (v(db) > thr) return v(dc) > thr
    ///
    /// return assault_standoff(candidate, best)               // the 5.0 ring
    /// ```
    ///
    /// **K2 is DAMAGE AT THAT DISTANCE, not "in range / out of range".** `docs/audit/recon-hex-comparators.md`
    /// §12-§13 called it an effective-range test; `sub_527130` is four SSE instructions
    /// (`0x527130`-`0x527157`) and they read `arg1 - arg0 * arg2 / [0x703F0C]`, i.e. base damage
    /// minus the distance falloff. Different question, different answer at every distance between.
    ///
    /// Operand order, which is the thing that inverts silently:
    ///
    /// ```asm
    /// 0x005b3510  comiss xmm0, [ebp - 0xc] / seta   ; xmm0 = t, [ebp-0xc] = dc  -> K1c = t > dc
    /// 0x005b3517  comiss xmm0, [ebp + 8]   / seta   ; [ebp+8] = db              -> K1b = t > db
    /// 0x005b3443  comiss xmm0, xmm1        / seta   ; xmm0 = v(dc), xmm1 = thr  -> K2c
    /// 0x005b3467  comiss xmm0, xmm1        / seta   ; xmm0 = v(db)              -> K2b
    /// 0x005b3538  cmp al, [ebp - 3]  / jne 0x5b368f ; K1c != K1b -> return K1c (al is already it)
    /// 0x005b3544  cmp bl, cl         / je  0x5b3635 ; K2c != K2b -> return K2c
    /// ```
    ///
    /// Both arguments are overwritten with their own distances before any of this
    /// (`0x5B32E8 fstp dword ptr [ebp + 8]`), which is why the argument order cannot be read off
    /// the pseudocode at all -- the same trap [`Self::assault_standoff`] documents.
    ///
    /// # ⚠️ Key K3 is NOT reproduced, and that is NOT a divergence -- it is unreachable in the
    /// ORIGINAL
    ///
    /// K3 ("hit chance at least `ai[+420]`", `sub_527930`) is computed **only when the two K2 flags
    /// DISAGREE**: `0x5B3470 cmp byte ptr [ebp-1], cl` / `0x5B3473 je 0x5B34C4` skips the whole
    /// block when they are equal. K3 is COMPARED **only when the two K2 flags AGREE**:
    /// `0x5B3544 cmp bl, cl` / `0x5B3546 je 0x5B3635`, and `bl`/`cl` are reloaded from those very
    /// slots at `0x5B3532`/`0x5B3535`. The two sets do not intersect, so on every path that reaches
    /// `cmp bh, [ebp-6]` both K3 flags are still the prologue's zero, and on every path where they
    /// are not, the function has already returned. `sub_527930` is called twice per comparison and
    /// its result is discarded every time. Almost certainly a bug in 1.64 (the guard reads as if it
    /// meant to be `==`), and for the port it means K3 costs nothing to leave out.
    ///
    /// 🟢 The standing project warning that `sub_527930` is `__usercall` with an `edi` mix-up is
    /// **false and is retracted here**: its prologue is `55 8bec 83ec2c`, it reads only `[ebp+8]`,
    /// `[ebp+0xc]` and `[ebp+0x10]`, its exits are bare `ret`, and the call site cleans 24 bytes for
    /// two calls (`0x5B3492 add esp, 0x18`) -- an ordinary `__cdecl` with three stack arguments.
    /// The registers in the Hex-Rays signature are fiction. Nothing needed to be carried from it
    /// anyway.
    ///
    /// # ⚠️ The vehicle branch is deliberately not reproduced, because it CRASHES the original
    ///
    /// `0x5B3557` (no person in the entity) runs the same shape off `tech.txt`'s `+132`/`+172` and
    /// calls `sub_5B23E0` twice with `ecx` explicitly zeroed (`0x5B35F2` and `0x5B3611`, bytes
    /// `33c9` at both), which dereferences `*(int*)0x0C`. An `AssaultTechEnemyNode` that reaches a
    /// reposition therefore takes an access violation in 1.64. This port answers
    /// [`AssaultArmament::None`] for a vehicle and falls to the tail; the crash is recorded in
    /// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md` as a lead, not reproduced.
    #[must_use]
    pub fn assault_prefers(&self, candidate: [f32; 2], best: [f32; 2]) -> bool {
        let dc = plane_distance(candidate, self.target);
        let db = plane_distance(best, self.target);
        match self.armament {
            AssaultArmament::Grenade { throw_distance } => {
                // `0x5B34F4 subss` then `0x5B3509 cmovbe` -- `max(throw - 1.0, 1.0)`.
                let reach = (throw_distance - 1.0).max(1.0);
                let key_candidate = reach > dc;
                let key_best = reach > db;
                if key_candidate != key_best {
                    return key_candidate;
                }
                // Both in reach: `0x5B3529` sets both K2 flags to `1`. Neither in reach: both stay
                // at the prologue's `0`. Either way K2 ties and the tail decides.
            }
            AssaultArmament::Firearm { damage, falloff } => {
                // `0x5B335B ucomiss` against `[0x682C0C]` (bytes `00 00 00 00`): a cartridge with
                // no falloff forces BOTH K2 flags to `1`, so K2 ties. 58 of the 61 shipped
                // cartridges are in that group.
                if falloff != 0.0 {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "the engine's own `cvtdq2ps` on the summed int damage"
                    )]
                    let full = damage as f32;
                    let threshold = self.damage_frac * full;
                    // `sub_527130`: `R - d * W / damage_fall_off_factor`.
                    let left =
                        |distance: f32| full - distance * falloff / self.damage_fall_off_factor;
                    let key_candidate = left(dc) > threshold;
                    let key_best = left(db) > threshold;
                    if key_candidate != key_best {
                        return key_candidate;
                    }
                }
            }
            // Empty hands, an unloaded gun or an item of any other type: every flag stays at the
            // prologue's zero and `0x5B3319 je 0x5B3645` goes straight to the tail.
            AssaultArmament::None => {}
        }
        self.assault_standoff(candidate, best)
    }
}
