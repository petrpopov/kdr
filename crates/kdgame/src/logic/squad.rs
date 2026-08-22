//! The player's squad: the bodies that persist across a level transition instead of being
//! re-created from scratch out of every level's own `Scripts/Spawn/<level>.txt`
//! (`logic::transitions`, `level::scene::GameScene::go_through_exit`).
//!
//! # What is (and is not) recovered from the original
//!
//! **What survives a crossing is not recovered from the binary.** The task brief's own recon
//! budget ran out on the abstract `PoL::Persistent` hierarchy (12 constructors near `0x62xxxx`,
//! never opened) before it could say which fields of a body actually outlive a level switch. Every
//! shape decision in this module — what a [`SquadMember`] carries, how [`land`] assigns hexes, what
//! happens on overflow — is therefore this port's own engineering choice, called out as such rather
//! than presented as a measured fact. What IS a corpus fact: `SpawnEntry::team == "player"`
//! (`sub_549160`'s faction encoding: `player`/`p` → 4) marks a body as belonging to the squad, the
//! same marker the task brief points at.
//!
//! # Not just the one protagonist
//!
//! `team == "player"` is carried by more than the obvious solo `player` row: `cybercenter.txt` and
//! `prison.txt` each carry THREE (`player`/`job`/`tony`, and `jerom`/`tony`/`job` respectively; the
//! `prison` three are the exact zone-contention losers `logic::spawn_runtime`'s own
//! `oracle/KNOWN_DIVERGENCES.md` entry already measures). These read like companion-recruitment
//! points rather than a second protagonist, but this module treats every `team == "player"` row
//! uniformly — there is no shipped signal this port can use to tell "the" protagonist apart from a
//! recruitable companion. See `oracle/KNOWN_DIVERGENCES.md`'s squad entry for what that costs: a
//! level's own roster is only ever seen when NO squad is being carried in.
//!
//! # How a "fresh" load differs from an "arriving" one
//!
//! This module itself does not know which level started a session. [`Squad::form`] is called
//! exactly when [`level::scene::GameScene`](super) loads WITHOUT an already-carried squad — in
//! practice that is the very first level of a run, but structurally it is true of any level loaded
//! that way (a debug `-level` jump included), and that is what tells the two cases apart, not the
//! level's name.

use super::cursor_manager::TargetSide;
use super::grid::Grid;
use super::movepoints::{Gait, Stance};
use super::spawn::Section;
use super::spawn_runtime::{Occupancy, PlacedCharacter};
use std::collections::BTreeMap;

/// `SpawnEntry::team` value marking a body as a squad member (`sub_549160`'s `player`/`p` → the
/// faction constant `4`).
pub const PLAYER_TEAM: &str = "player";

/// M5.4: whether a body on `team` can be SELECTED by the tactical cursor -- `sub_56ED30`'s cursor
/// choice and `SelectCursorMgr::test` (`level/scene.rs`'s task brief) each independently gate this
/// on `team == 4` (i.e. `team == `[`PLAYER_TEAM`]); `possess_any` is the M5.4 debug flag
/// (`-possess-any` / live `KeyP`, `crate::core::cli::LaunchOptions::possess_any`) the
/// 2026-08-01 overlapping-characters investigation asked for, and is EXACTLY what removes both of
/// those checks at once -- there is deliberately only one place this predicate lives, so a review
/// can see the whole gate in one function rather than trusting two call sites to agree by hand.
///
/// `sub_56B0E0` (the actual selection setter) is itself team-agnostic -- it does the same work for
/// any body regardless of team (task brief) -- so this predicate is a GATE a caller checks before
/// calling that setter, not a change to what the setter itself does.
#[must_use]
pub fn can_select(team: &str, possess_any: bool) -> bool {
    possess_any || team == PLAYER_TEAM
}

/// M5.4: the coarse [`TargetSide`] a raw spawn-table `team` string resolves to --
/// `crate::logic::cursor_manager::choose_cursor_manager`'s chain branches on this. Lives HERE,
/// beside [`can_select`] (the other half of the same "what does this team string mean" question),
/// rather than in `level::scene` where an earlier revision kept it -- `crate::logic::cursor_manager`'s
/// own module doc promises "a future session that recovers a real side table only has to change
/// ONE call site"; that promise only holds if team-string resolution has exactly one home, and this
/// is it.
///
/// Always [`TargetSide::Player`] or [`TargetSide::Other`], never [`TargetSide::Enemy`] -- see
/// `crate::logic::cursor_manager`'s own module doc for why (no team-string -> side-integer table
/// has been recovered anywhere in this crate's corpus).
#[must_use]
pub fn side_of(team: &str) -> TargetSide {
    if team == PLAYER_TEAM {
        TargetSide::Player
    } else {
        TargetSide::Other
    }
}

/// Everything about one squad member this port carries across a level transition. Deliberately
/// smaller than [`PlacedCharacter`]: `section` is always [`Section::People`] (see [`Squad::form`]'s
/// own doc for why), and `hex`/`position`/`facing_degrees`/`team`/`record` are all either
/// re-derived at arrival ([`land`]) or meaningless once a body is no longer tied to one
/// `SpawnEntry` row.
///
/// # Поза едет вместе с телом
///
/// [`Self::gait`]/[`Self::stance`] — единственные два поля здесь, которые НЕ приходят из
/// `SpawnEntry`: это живое состояние тела, снятое перед выходом с карты
/// ([`Squad::adopt_poses`]). Разведка `docs/audit/recon-gait-and-yes-no-keys.md` §2:
///
/// * [ДИЗ] `sub_545F70` пишет походку в `GraphHuman+44` — поле ТЕЛА, а не формы экрана;
/// * [ВЫВ] слот 3 vtable `GraphHuman` (`sub_547370`) сериализует ровно `+48`/`+44`/`+52`, то есть
///   это персистентное состояние;
/// * [ВЫВ] `UsualLevelEnter` слот 1 (`sub_5107C0`) не конструирует сущностей вовсе — он получает
///   готовый контейнер уже существующих тел и только РАЗМЕЩАЕТ их, так что `+44`/`+48` едут с
///   телом просто потому, что тело то же самое.
///
/// Порт тела не переносит (он их пересоздаёт из `people.txt` на каждой карте), поэтому две оси
/// позы переносятся ЯВНО — иначе арифметика конструктора `sub_545720` («шаг / стоя») подменяет
/// собой состояние игрока, что и было живым дефектом 2026-08-16.
#[derive(Debug, Clone, PartialEq)]
pub struct SquadMember {
    /// `sys_name` into `people.txt`, matching [`PlacedCharacter::person`].
    pub person: String,
    pub label: String,
    /// Copied verbatim from the [`PlacedCharacter`] this member was formed from, or from `land`'s
    /// caller. See [`crate::logic::spawn_runtime`]'s module doc for the slot names.
    pub items: Vec<(&'static str, Vec<String>)>,
    /// `GraphHuman+44` — бег/шаг. [`Gait::Walk`] у только что сформированного отряда: ровно то,
    /// что даёт конструктор тела (`sub_545720`).
    pub gait: Gait,
    /// `GraphHuman+48` — присед/стойка. [`Stance::SimpleStand`] по той же причине.
    ///
    /// ⚠️ Стоит **7 MP** на смену (`dword_703EA4`), так что потерянная при переходе стойка — это
    /// ещё и потерянные очки хода.
    pub stance: Stance,
}

impl SquadMember {
    fn from_placed(placed: &PlacedCharacter) -> Self {
        SquadMember {
            person: placed.person.clone(),
            label: placed.label.clone(),
            items: placed.items.clone(),
            // Отряд формируется из СВЕЖЕ расставленных тел, а свежее тело в оригинале — «шаг /
            // стоя» (`sub_545720`, `docs/audit/recon-gait-and-yes-no-keys.md` §2). Живая поза
            // попадает сюда позже, через `Squad::adopt_poses`.
            gait: Gait::default(),
            stance: Stance::default(),
        }
    }
}

/// The player's whole squad — a body list that outlives any one [`level::scene::GameScene`](super)
/// load.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Squad {
    pub members: Vec<SquadMember>,
}

impl Squad {
    /// Whether `placed` belongs to the squad rather than the level's ordinary population —
    /// `SpawnEntry::team == `[`PLAYER_TEAM`], matching `sub_549160`'s `player`/`p` branch.
    #[must_use]
    pub fn is_member(placed: &PlacedCharacter) -> bool {
        placed.team == PLAYER_TEAM
    }

    /// Forms a squad from a level's OWN spawn-table population — called exactly once per session,
    /// on whichever level loads WITHOUT an already-carried squad (see the module doc). Only
    /// [`Section::People`] bodies can join: no skin/species table backs a `Vehicles`/`Traders`
    /// identity at all (`spawn_runtime`'s own module doc), so a squad member sourced from either
    /// could never be drawn regardless — restricting at formation time means [`land`] never has to
    /// re-check this later.
    #[must_use]
    pub fn form(placed: &[PlacedCharacter]) -> Self {
        let members = placed
            .iter()
            .filter(|body| body.section == Section::People && Self::is_member(body))
            .map(SquadMember::from_placed)
            .collect();
        Squad { members }
    }

    /// Снимает ЖИВУЮ позу с тел и кладёт её в отряд — то, что уезжает на следующую карту.
    ///
    /// `poses` — `(походка, стойка)` каждого отрядного тела В ТОМ ЖЕ ПОРЯДКЕ, в каком лежат
    /// [`Self::members`]. Порядок сходится по построению, и это не совпадение: и [`form`](Self::form)
    /// (фильтр по `all_placed`), и [`land`] (`zip` по `members`) обходят один и тот же список слева
    /// направо, а состав отряда внутри уровня не меняется.
    ///
    /// Лишние `poses` игнорируются, недостающие оставляют бойцу его прежнюю позу — `zip`, а не
    /// индексация: рассинхрон длин не должен ни паниковать, ни молча сдвигать позы на соседа.
    ///
    /// ⛔ Вето `sub_514A70` («может ли это тело бежать») здесь НЕ применяется и применяться не
    /// должно: тут снимают состояние, а не назначают его. Вето живёт на другом конце переезда,
    /// там, где у прибывшего тела уже посчитан `can_run`
    /// (`crate::level::scene::PopulationPlacement::can_run`), — оно и гасит бег персонально
    /// перегруженному бойцу, молча заменяя бег шагом.
    pub fn adopt_poses<I: IntoIterator<Item = (Gait, Stance)>>(&mut self, poses: I) {
        for (member, (gait, stance)) in self.members.iter_mut().zip(poses) {
            member.gait = gait;
            member.stance = stance;
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.members.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }
}

/// ≙ the absolute limit of `sub_5C64B0(candidate, 4)`: the join is refused once the player's team
/// already holds this many entities. `[ПСК]` `предел = 8; … если всего >= 8: отказ`, and the
/// refusal posts `gqs_can_not_add_hero`.
///
/// ⚠️ The original has a SECOND, tighter limit — 5 per category of byte `+108` — which this port
/// does not reproduce, because what `+108` is has not been established. See
/// [`crate::level::scene::GameScene`]'s `join_refusal` for the full note.
pub const SQUAD_LIMIT: usize = 8;

/// ⭐ Второй, ТЕСНЫЙ предел того же `sub_5C64B0`: не больше стольких тел ОДНОЙ категории.
/// `[ДИЗ]` `0x5C6572 mov edx, 5` / `0x5C6577 cmovne ecx, edx`.
///
/// Категория — байт `+108`, то есть отрицание колонки `cannot_dismiss`
/// ([`crate::level::scene::PopulationPlacement::cannot_dismiss`]). `[ДАН]` `cannot_dismiss = yes`
/// стоит ровно у `player`, поэтому игрок сидит в своей категории один, а все двенадцать вербуемых
/// героев делят вторую. ⇒ **предел отряда на шипнутых данных = 6: игрок плюс пять героев**, и
/// порог `SQUAD_LIMIT` при этом не срабатывает никогда.
pub const SQUAD_KIND_LIMIT: usize = 5;

// ---------------------------------------------------------------------------
// C2: the roster of characters allowed to join
// ---------------------------------------------------------------------------

/// ≙ the roster object `sub_5CA090()` returns — `QuestServer + 0x8C`, the table of `sys_id`s that
/// are ALLOWED into the squad. It is not the squad: a name can sit here for a whole episode before
/// its owner joins.
///
/// # ⭐ It is a COUNTER table, not a set
///
/// `[ДИЗ]` the reader `sub_5CA0A0` looks the name up and compares the node's own counter, so
/// "admitted" means **strictly positive**, not "present":
///
/// ```text
/// 0x5CA0A6  add ecx, 0x8c          ; the table
/// 0x5CA0AC  call 0x5CB3B0          ; find the node for this string
/// 0x5CA0B5  cmp dword ptr [eax + 0x10], 0
/// 0x5CA0B9  jle нет                ; counter <= 0 -> not admitted
/// ```
///
/// `sub_5C9640` (`0x5C966A lea esi, [ecx + 0x8c]`) increments that counter, `sub_5CA730`
/// decrements it. Both have exactly one caller each: `PoL::HeroAct` `0x5D11E0`.
///
/// # ⛔ Every hero verb writes here — the byte that gates it is `1` in BOTH constructors
///
/// `[ДИЗ]` `PoL::HeroAct::update` `0x5D11E0` gates the write on field `+9`, and both factories set
/// that field to `1`:
///
/// ```text
/// 0x5D11F8  cmp byte ptr [esi + 9], 0     ; add branch: write into the roster?
/// 0x5D11FD  call 0x5CA090 / 0x5C9640      ; counter += 1
/// 0x5D1234  cmp byte ptr [esi + 9], 0     ; remove branch: same gate
/// 0x5D123B  call 0x5CA090 / 0x5CA730      ; counter -= 1
///
/// 0x62A2F5  push 1                        ; factory sub_62A2B0: arg4 -> +9 = 1
/// 0x5D1183  mov dword ptr [esi + 8], 0x101; factory sub_62A4F0 via ctor 0x5D1140: +8 = +9 = 1
/// ```
///
/// ⇒ `add_hero`, `force_add_hero` and `remove_hero` all move this counter, whichever factory the
/// parser picks for each. The two factories differ only in field `+8`, "ask the player", which is
/// not this type's business.
///
/// **This corrects a belief the port held until 2026-08-20** — that only `force_add_hero` wrote
/// here and that the roster's seed was an unfound writer. There is no seed: the roster starts empty
/// and `add_hero` fills it itself. While the old reading stood, **none of the campaign's twelve
/// recruitable heroes could ever join**. Разбор:
/// `docs/history/2026-08-20-seven-priorities-recon.md`, отчёт
/// `docs/audit/recon-hero-recruit-and-npc-talk.md` §1.3.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeroRoster {
    /// `sys_id` → the node counter of `QuestServer + 0x8C`. A name is admitted while its counter is
    /// strictly positive; a name that never appeared and a name counted back down to zero are the
    /// same answer, which is why zero entries are dropped rather than kept.
    counts: BTreeMap<String, i32>,
}

impl HeroRoster {
    /// An empty roster — the state a new game starts in, and the state the original starts in too:
    /// `sub_5CAC80` clears the table and nothing seeds it.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// ≙ `sub_5C9640` — the counter for `sys_id` goes up by one. Answers whether that made the name
    /// admitted (the `0 → 1` crossing), so a caller can tell "newly admitted" from "already was".
    pub fn allow(&mut self, sys_id: &str) -> bool {
        let count = self.counts.entry(sys_id.to_owned()).or_insert(0);
        let was_admitted = *count > 0;
        *count += 1;
        !was_admitted
    }

    /// ≙ `sub_5CA730` — the counter goes down by one. Answers whether that took the name OUT of the
    /// admitted set (the `1 → 0` crossing).
    ///
    /// Reached from shipped data: `remove_hero` occurs 35 times and its factory carries the same
    /// `+9 = 1`. The counter is allowed to sit at zero rather than going negative — `sub_5CB3B0`
    /// creates the node on demand and the reader only ever asks `> 0`, so the distinction is not
    /// observable, and clamping keeps a stray `remove_hero` from putting a name into debt that a
    /// later single `add_hero` could not pay off.
    pub fn forbid(&mut self, sys_id: &str) -> bool {
        let Some(count) = self.counts.get_mut(sys_id) else {
            return false;
        };
        let was_admitted = *count > 0;
        *count = (*count - 1).max(0);
        if *count == 0 {
            self.counts.remove(sys_id);
        }
        was_admitted
    }

    /// ≙ `sub_5CA0A0` — the check the join path opens with. Called from
    /// [`crate::level::scene::GameScene`]'s `ScriptWorld::squad_add`.
    #[must_use]
    pub fn allows(&self, sys_id: &str) -> bool {
        self.count(sys_id) > 0
    }

    /// The raw counter behind [`Self::allows`] — `0` for a name that was never written or was
    /// counted back down.
    #[must_use]
    pub fn count(&self, sys_id: &str) -> i32 {
        self.counts.get(sys_id).copied().unwrap_or(0)
    }

    /// Every admitted `sys_id`, in sorted order — for diagnostics and tests.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.counts.keys().map(String::as_str)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.counts.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }
}

/// The single [`HeroRoster`] of a run — ≙ the singleton `sub_5CA090()` returns.
///
/// It lives here rather than on `GameScene` because **it outlives a level**:
/// `docs/audit/recon-script-06-campaign.md` §Вопрос 5 — the squad is global, and so is the list of
/// who may be in it. `sub_5CA090()` is a process-wide accessor, not a field of the level.
///
/// Per THREAD rather than per process, and for the same two reasons
/// [`crate::logic::pol::runtime`]'s own singleton is: the game runs its logic on one thread, so the
/// two are the same thing at run time, while `cargo test` gives every test its own thread and
/// therefore its own clean roster with no ordering between tests.
///
/// There is no `init`: unlike the campaign there is nothing to load — the roster is built by the
/// acts that run, and its starting content is the open question the type's own doc states.
pub mod roster {
    use super::HeroRoster;
    use std::cell::RefCell;

    thread_local! {
        /// ≙ the object behind `sub_5CA090()`.
        static ROSTER: RefCell<HeroRoster> = RefCell::new(HeroRoster::new());
    }

    /// Do something with the roster.
    ///
    /// # Panics
    /// If called re-entrantly (a closure that calls `with` again). Nothing does.
    pub fn with<R>(body: impl FnOnce(&mut HeroRoster) -> R) -> R {
        ROSTER.with(|cell| body(&mut cell.borrow_mut()))
    }

    /// Read the roster without being able to change it.
    ///
    /// # Panics
    /// If called from inside [`with`].
    pub fn peek<R>(body: impl FnOnce(&HeroRoster) -> R) -> R {
        ROSTER.with(|cell| body(&cell.borrow()))
    }

    /// Empty the roster — a new run, or a test that wants the starting state stated out loud.
    pub fn reset() {
        ROSTER.with(|cell| *cell.borrow_mut() = HeroRoster::new());
    }
}

/// Places the squad on `grid`, preferring `landing_hexes` (the destination's crossing-point hexes,
/// in grid order — `transitions::CrossingPoints::hexes`) in ORDER, but skipping any hex `occupied`
/// already marks claimed -- by an earlier member of this very call, or by anybody else that shares
/// the same [`Occupancy`]. Every hex this function hands out is marked claimed in `occupied`
/// before returning, so a caller sharing one [`Occupancy`] between `land` and
/// [`populate_into`](crate::logic::spawn_runtime::populate_into) never sees an ordinary spawned
/// body and a landing squad member on one hex (see [`Occupancy`]'s own doc for why this is a
/// reconstruction, not a recovered fact).
///
/// ⭐ **У ЕДИНСТВЕННОГО настоящего вызывающего — `level::scene::load_population` — `land` идёт
/// ПЕРВЫМ, до прохода расстановки** (`[ДИЗ]` `sub_54DD60`: событие пересадки отряда уходит на шину
/// по `0x54E267`, расстановка зовётся только по `0x54E294`; разбор — в доке `load_population`).
/// То есть в жизни это `land` занимает клетки, а население садится вокруг, а не наоборот. Сама
/// функция порядка не знает и знать не должна: она умеет ровно «не садиться на занятое», в какую
/// бы сторону ни шло вытеснение.
///
/// `landing_hexes` is empty when the crossing has no known arrival point at all
/// (`transitions::arrival` returning `None` for a one-way stub, or the grid simply not carrying the
/// requested point number) — the squad still has to land SOMEWHERE, so every member falls back to
/// [`nearest_unclaimed_hexes`] anchored on the whole grid's own centroid.
///
/// # Overflow (and now, occupied landing hexes too)
///
/// When the squad is LARGER than `landing_hexes`, or when `landing_hexes` itself does not have
/// enough FREE hexes (some already claimed) — the shortfall is filled by the grid's own nearest
/// still-unclaimed hexes to the landing patch's centroid ([`nearest_unclaimed_hexes`]), so nobody
/// is silently dropped, and nobody is silently seated on top of somebody else, just because the
/// patch ran out or was partly occupied already.
///
/// # Facing
///
/// Every arriving member faces `0.0` (world `+Z`) — a fixed, explicit default, not a measured fact.
/// Unlike an ordinary `SpawnEntry::direction` cell, `.grid`'s `Joint` bitmask carries no heading
/// information whatsoever, so there is nothing data-driven to read here at all.
#[must_use]
pub fn land(
    squad: &Squad,
    grid: &Grid,
    landing_hexes: &[usize],
    occupied: &mut Occupancy,
) -> Vec<PlacedCharacter> {
    if squad.is_empty() {
        return Vec::new();
    }
    let mut hexes: Vec<usize> = Vec::with_capacity(squad.len());
    for &hex in landing_hexes {
        if hexes.len() >= squad.len() {
            break;
        }
        if occupied.is_free(hex) {
            occupied.claim(hex);
            hexes.push(hex);
        }
    }
    if hexes.len() < squad.len() {
        let anchor = centroid(grid, landing_hexes);
        let borrowed = nearest_unclaimed_hexes(grid, anchor, occupied, squad.len() - hexes.len());
        for &hex in &borrowed {
            occupied.claim(hex);
        }
        hexes.extend(borrowed);
    }
    squad
        .members
        .iter()
        .zip(hexes)
        .map(|(member, hex)| PlacedCharacter {
            person: member.person.clone(),
            section: Section::People,
            hex,
            position: grid.hexes[hex].center,
            // A carried squad has no spawn row, so it takes exactly the branch a body with no
            // `direction` data takes in the original: the STORED facing `0.0`
            // (`crate::logic::spawn_runtime::resolve_direction`'s own sentinel, `sub_54B1D0`'s
            // `return 0.0`, and the `0` a body reset writes into `Person+0x170` in `sub_436830`),
            // i.e. looking along `-Y`. This is a finished angle in degrees, NOT a clock hour --
            // running it through `facing::facing_degrees_from_clock_hour` would read it as twelve
            // o'clock and turn every squad member 180 degrees around.
            facing_degrees: 0.0,
            team: PLAYER_TEAM.to_owned(),
            label: member.label.clone(),
            record: 0,
            items: member.items.clone(),
        })
        .collect()
}

/// The centre of `hexes`' world-space positions, or the WHOLE grid's centre when `hexes` is empty
/// (see [`land`]'s own doc for when that happens). `[0.0; 3]` only for a grid with no hexes at all —
/// never shipped, but a real value beats dividing by zero.
fn centroid(grid: &Grid, hexes: &[usize]) -> [f32; 3] {
    if hexes.is_empty() {
        return centroid_of(grid.hexes.iter().map(|hex| hex.center));
    }
    centroid_of(hexes.iter().map(|&index| grid.hexes[index].center))
}

fn centroid_of(points: impl ExactSizeIterator<Item = [f32; 3]>) -> [f32; 3] {
    let count = points.len();
    if count == 0 {
        return [0.0, 0.0, 0.0];
    }
    let mut sum = [0.0f32; 3];
    for point in points {
        for (axis, value) in point.into_iter().enumerate() {
            sum[axis] += value;
        }
    }
    let count = count as f32;
    [sum[0] / count, sum[1] / count, sum[2] / count]
}

/// The `need` hexes of `grid` [`Occupancy::is_free`] leaves free, nearest to `anchor` first
/// (squared distance), ties broken by ascending grid index so the result is deterministic
/// regardless of float rounding. Does NOT itself claim any of the hexes it returns -- the caller
/// ([`land`]) does that, since it also needs to fold the returned hexes into its own placement
/// list first. Fewer than `need` hexes come back only when the WHOLE grid has fewer free hexes
/// than that — never observed in the corpus (every shipped grid is far larger than the largest
/// squad this module ever forms) — in which case [`land`]'s `zip` simply leaves the members that
/// could not get a hex without one, rather than panicking or fabricating a hex that does not
/// exist.
fn nearest_unclaimed_hexes(
    grid: &Grid,
    anchor: [f32; 3],
    occupied: &Occupancy,
    need: usize,
) -> Vec<usize> {
    let mut candidates: Vec<(f32, usize)> = grid
        .hexes
        .iter()
        .enumerate()
        .filter(|(index, _)| occupied.is_free(*index))
        .map(|(index, hex)| (squared_distance(hex.center, anchor), index))
        .collect();
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    candidates
        .into_iter()
        .take(need)
        .map(|(_, index)| index)
        .collect()
}

fn squared_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|axis| (a[axis] - b[axis]).powi(2)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Hex, EDGES};
    use std::collections::BTreeSet;

    fn hex(x: f32, y: f32, z: f32) -> Hex {
        Hex {
            center: [x, y, z],
            costs: [100; EDGES],
            property: None,
        }
    }

    /// A grid of `count` hexes on a line, `10.0` apart -- distinct enough that nearest-hex search
    /// has an unambiguous answer.
    fn line_grid(count: usize) -> Grid {
        Grid {
            level: "test".to_owned(),
            width: count,
            height: 1,
            hex_size: 1.0,
            hexes: (0..count).map(|i| hex(i as f32 * 10.0, 0.0, 0.0)).collect(),
            properties: Vec::new(),
        }
    }

    fn placed(person: &str, team: &str, section: Section) -> PlacedCharacter {
        PlacedCharacter {
            person: person.to_owned(),
            section,
            hex: 0,
            position: [0.0; 3],
            facing_degrees: -540.0,
            team: team.to_owned(),
            label: "lbl".to_owned(),
            record: 7,
            items: vec![("hands", vec!["gun".to_owned()])],
        }
    }

    // -----------------------------------------------------------------------------------------
    // is_member / form -- mutation: must key on team, not on section or anything else
    // -----------------------------------------------------------------------------------------

    #[test]
    fn is_member_is_exactly_the_player_team_string() {
        assert!(Squad::is_member(&placed("hero", "player", Section::People)));
        assert!(!Squad::is_member(&placed("hero", "enemy", Section::People)));
        assert!(!Squad::is_member(&placed(
            "hero",
            "civilian",
            Section::People
        )));
        assert!(!Squad::is_member(&placed("hero", "", Section::People)));
    }

    // -----------------------------------------------------------------------------------------
    // can_select -- M5.4's selection gate, the direct user requirement this is a regression test
    // for: a non-player body must not be selectable by default, and MUST become selectable the
    // moment the debug flag is on.
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_non_player_team_cannot_be_selected_by_default() {
        for team in ["enemy", "civilian", "specops", "mercenaries", ""] {
            assert!(
                !can_select(team, false),
                "{team:?} must not be selectable without possess_any"
            );
        }
    }

    #[test]
    fn possess_any_makes_every_team_selectable() {
        for team in [
            "enemy",
            "civilian",
            "specops",
            "mercenaries",
            "",
            PLAYER_TEAM,
        ] {
            assert!(
                can_select(team, true),
                "{team:?} must be selectable under possess_any"
            );
        }
    }

    #[test]
    fn the_player_team_is_always_selectable_regardless_of_the_flag() {
        assert!(can_select(PLAYER_TEAM, false));
        assert!(can_select(PLAYER_TEAM, true));
    }

    // -----------------------------------------------------------------------------------------
    // side_of
    // -----------------------------------------------------------------------------------------

    #[test]
    fn side_of_the_player_team_is_player() {
        assert_eq!(side_of(PLAYER_TEAM), TargetSide::Player);
    }

    #[test]
    fn side_of_every_other_team_is_other_never_enemy() {
        for team in ["enemy", "civilian", "specops", "mercenaries", ""] {
            assert_eq!(
                side_of(team),
                TargetSide::Other,
                "{team:?} must resolve to Other, not Enemy -- no side table is recovered yet"
            );
        }
    }

    #[test]
    fn form_takes_every_player_team_people_body_and_nothing_else() {
        let bodies = vec![
            placed("player", "player", Section::People),
            placed("job", "player", Section::People),
            placed("loris", "enemy", Section::People),
            // A `Vehicles`/`Traders` body can never be drawn (no skin/species data), so even a
            // (never-shipped) `team == "player"` one must not join the squad.
            placed("patrol_drone", "player", Section::Vehicles),
            placed("samlee", "player", Section::Traders),
        ];
        let squad = Squad::form(&bodies);
        assert_eq!(
            squad
                .members
                .iter()
                .map(|member| member.person.as_str())
                .collect::<Vec<_>>(),
            ["player", "job"]
        );
    }

    #[test]
    fn form_preserves_label_and_items_but_not_position_or_record() {
        let bodies = vec![placed("player", "player", Section::People)];
        let squad = Squad::form(&bodies);
        assert_eq!(squad.members[0].label, "lbl");
        assert_eq!(
            squad.members[0].items,
            vec![("hands", vec!["gun".to_owned()])]
        );
    }

    #[test]
    fn an_empty_placed_list_forms_an_empty_squad() {
        assert!(Squad::form(&[]).is_empty());
        assert_eq!(Squad::form(&[]).len(), 0);
    }

    /// Свежесформированный отряд стоит ровно там, где его оставляет конструктор тела
    /// (`sub_545720`: шаг / стоя). Мутант, поставивший бег дефолтом, ломается здесь.
    #[test]
    fn a_freshly_formed_member_walks_and_stands_like_a_new_body() {
        let squad = Squad::form(&[placed("player", "player", Section::People)]);
        assert_eq!(squad.members[0].gait, Gait::Walk);
        assert_eq!(squad.members[0].stance, Stance::SimpleStand);
    }

    /// ⭐ То, ради чего поля вообще заведены: живая поза снимается с тел и уезжает с отрядом.
    /// Обе оси, точными значениями, и в ПОРЯДКЕ бойцов — сдвиг на соседа тест не переживёт.
    #[test]
    fn adopt_poses_takes_both_axes_in_member_order() {
        let mut squad = squad_of(&["player", "job", "tony"]);
        squad.adopt_poses([
            (Gait::Run, Stance::SimpleStand),
            (Gait::Walk, Stance::Crouch),
            (Gait::Run, Stance::GuardStand),
        ]);
        assert_eq!(
            squad
                .members
                .iter()
                .map(|member| (member.person.as_str(), member.gait, member.stance))
                .collect::<Vec<_>>(),
            [
                ("player", Gait::Run, Stance::SimpleStand),
                ("job", Gait::Walk, Stance::Crouch),
                ("tony", Gait::Run, Stance::GuardStand),
            ]
        );
    }

    /// Рассинхрон длин не должен ни паниковать, ни сдвигать позу на соседа: лишние позы
    /// отбрасываются, недостающие оставляют бойцу его прежнюю.
    #[test]
    fn adopt_poses_zips_rather_than_indexes() {
        let mut squad = squad_of(&["player", "job"]);
        squad.adopt_poses([(Gait::Run, Stance::Crouch)]);
        assert_eq!(
            (squad.members[0].gait, squad.members[0].stance),
            (Gait::Run, Stance::Crouch)
        );
        assert_eq!(
            (squad.members[1].gait, squad.members[1].stance),
            (Gait::Walk, Stance::SimpleStand),
            "второму позы не досталось -- он обязан остаться при своей, а не забрать чужую"
        );

        let mut squad = squad_of(&["player"]);
        squad.adopt_poses([
            (Gait::Run, Stance::SimpleStand),
            (Gait::Walk, Stance::Crouch),
        ]);
        assert_eq!(
            (squad.members[0].gait, squad.members[0].stance),
            (Gait::Run, Stance::SimpleStand)
        );
    }

    // -----------------------------------------------------------------------------------------
    // land -- mutation: N members must take N DISTINCT hexes, in squad order
    // -----------------------------------------------------------------------------------------

    fn squad_of(names: &[&str]) -> Squad {
        Squad {
            members: names
                .iter()
                .map(|name| SquadMember {
                    person: (*name).to_owned(),
                    label: "lbl".to_owned(),
                    items: Vec::new(),
                    gait: Gait::Walk,
                    stance: Stance::SimpleStand,
                })
                .collect(),
        }
    }

    fn fresh(grid: &Grid) -> Occupancy {
        Occupancy::new(grid.hexes.len())
    }

    #[test]
    fn each_member_lands_on_its_own_hex_in_order() {
        let grid = line_grid(6);
        let squad = squad_of(&["a", "b", "c"]);
        let placed = land(&squad, &grid, &[3, 4, 5], &mut fresh(&grid));
        assert_eq!(
            placed.iter().map(|body| body.hex).collect::<Vec<_>>(),
            [3, 4, 5]
        );
        assert_eq!(
            placed
                .iter()
                .map(|body| body.person.as_str())
                .collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
    }

    #[test]
    fn landing_a_body_sets_team_and_the_hexs_own_position() {
        let grid = line_grid(2);
        let squad = squad_of(&["a"]);
        let placed = land(&squad, &grid, &[1], &mut fresh(&grid));
        assert_eq!(placed[0].team, PLAYER_TEAM);
        assert_eq!(placed[0].position, grid.hexes[1].center);
        assert_eq!(placed[0].section, Section::People);
        assert_eq!(
            placed[0].facing_degrees, 0.0,
            "no data-driven heading exists, so a landed body takes the SAME `no direction` \
             branch a spawn row with an empty `direction` cell takes -- the stored facing 0.0"
        );
    }

    /// A landed squad member and an empty-`direction` spawn body are one branch, not two: both
    /// must end up looking the same way (`-Y`). Pinned across the module boundary because the two
    /// values are produced in different files and drifted apart once already -- `land` wrote a
    /// literal `0.0` meaning "stored zero" while `resolve_direction`'s `0.0` was still a raw clock
    /// hour that a downstream conversion turned into twelve o'clock, 180 degrees away.
    #[test]
    fn a_landed_body_looks_the_same_way_as_a_body_with_no_direction_data() {
        use crate::logic::facing;
        use crate::logic::rng::Lehmer;
        use crate::logic::spawn_runtime::resolve_direction;

        let grid = line_grid(2);
        let squad = squad_of(&["a"]);
        let landed = land(&squad, &grid, &[1], &mut fresh(&grid));

        let mut rng = Lehmer::new(7);
        let no_data = resolve_direction("", &mut rng);

        assert_eq!(
            landed[0].facing_degrees, no_data,
            "the two `no direction` sources must agree exactly"
        );
        let looking = facing::forward(landed[0].facing_degrees.to_radians());
        assert!(
            (looking - glam::Vec2::new(0.0, -1.0)).length() < 1.0e-5,
            "a landed body must look along -Y, got {looking:?}"
        );
    }

    #[test]
    fn an_empty_squad_lands_nobody() {
        let grid = line_grid(3);
        assert!(land(&Squad::default(), &grid, &[0, 1], &mut fresh(&grid)).is_empty());
    }

    #[test]
    fn more_hexes_than_the_squad_leaves_the_extra_hexes_unused() {
        let grid = line_grid(6);
        let squad = squad_of(&["a"]);
        let placed = land(&squad, &grid, &[2, 3, 4, 5], &mut fresh(&grid));
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[0].hex, 2, "only the first landing hex is taken");
    }

    #[test]
    fn overflow_fills_the_shortfall_with_distinct_nearby_hexes() {
        // 5 hexes on a line 10 apart; a 4-member squad against a 2-hex patch [0, 1] must borrow 2
        // more, and the nearest unclaimed ones (by distance to the patch's own centroid, 5.0) are
        // 2 and then 3 or 4 -- whichever, they must be DISTINCT from each other and from [0, 1].
        let grid = line_grid(5);
        let squad = squad_of(&["a", "b", "c", "d"]);
        let placed = land(&squad, &grid, &[0, 1], &mut fresh(&grid));
        let hexes: BTreeSet<usize> = placed.iter().map(|body| body.hex).collect();
        assert_eq!(hexes.len(), 4, "no member may share a hex with another");
        assert!(hexes.contains(&0) && hexes.contains(&1));
    }

    #[test]
    fn overflow_prefers_the_hex_nearest_the_landing_patchs_centroid() {
        // Patch centroid is at x=5.0 (hex 0 at x=0 alone). The nearest UNCLAIMED hex is index 1
        // (x=10), not index 4 (x=40).
        let grid = line_grid(5);
        let squad = squad_of(&["a", "b"]);
        let placed = land(&squad, &grid, &[0], &mut fresh(&grid));
        assert_eq!(placed[1].hex, 1);
    }

    #[test]
    fn a_distance_tie_is_broken_by_ascending_grid_index() {
        // Hex 1 (x=10) is the landing patch; hexes 0 (x=0) and 2 (x=20) are EXACTLY equidistant
        // from it. The lower index must win, deterministically.
        let grid = line_grid(3);
        let squad = squad_of(&["a", "b"]);
        let placed = land(&squad, &grid, &[1], &mut fresh(&grid));
        assert_eq!(placed[1].hex, 0, "hex 0 must win the tie over hex 2");
    }

    #[test]
    fn no_landing_hexes_at_all_falls_back_to_the_whole_grids_centroid() {
        let grid = line_grid(5); // centroid x = 20.0 -> nearest hex is index 2 (x=20)
        let squad = squad_of(&["a"]);
        let placed = land(&squad, &grid, &[], &mut fresh(&grid));
        assert_eq!(placed[0].hex, 2);
    }

    #[test]
    fn landing_is_deterministic_across_repeated_calls() {
        let grid = line_grid(9);
        let squad = squad_of(&["a", "b", "c", "d", "e"]);
        let first = land(&squad, &grid, &[0, 1], &mut fresh(&grid));
        let second = land(&squad, &grid, &[0, 1], &mut fresh(&grid));
        assert_eq!(first, second);
    }

    // -----------------------------------------------------------------------------------------
    // land + shared Occupancy -- mutation: a squad must not sit down on a hex an ordinary spawned
    // body already claimed, and must mark the hexes it DOES take, so a later caller sharing the
    // same Occupancy sees them as taken too.
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_squad_skips_a_landing_hex_an_earlier_populate_pass_already_claimed() {
        // Landing patch is [1, 2]; hex 1 is already occupied (as if `populate_into` had put an
        // ordinary NPC there against the SAME Occupancy) -- the squad must take 2, then borrow the
        // nearest free hex instead of hex 1.
        let grid = line_grid(4);
        let mut occupied = fresh(&grid);
        occupied.claim(1);
        let squad = squad_of(&["a", "b"]);
        let placed = land(&squad, &grid, &[1, 2], &mut occupied);
        let hexes: BTreeSet<usize> = placed.iter().map(|body| body.hex).collect();
        assert_eq!(placed.len(), 2, "the squad must not be lost");
        assert!(
            !hexes.contains(&1),
            "hex 1 was already claimed and must not be handed to the squad too"
        );
        assert!(
            hexes.contains(&2),
            "hex 2 was free and part of the landing patch"
        );
    }

    #[test]
    fn land_claims_every_hex_it_hands_out_in_the_shared_occupancy() {
        let grid = line_grid(4);
        let mut occupied = fresh(&grid);
        let squad = squad_of(&["a", "b"]);
        let placed = land(&squad, &grid, &[0, 1], &mut occupied);
        for body in &placed {
            assert!(
                !occupied.is_free(body.hex),
                "a hex `land` hands out must be marked claimed for the next caller"
            );
        }
    }

    // -----------------------------------------------------------------------------------------
    // C2: the roster (`sub_5CA090()`)
    // -----------------------------------------------------------------------------------------

    /// ⭐ The starting state, stated out loud rather than left implicit: **empty**, because what
    /// seeds it in the original was never established. The moment recon finds the writer, this
    /// test is the one that has to change, and it is here so that the change is deliberate.
    #[test]
    fn a_fresh_roster_is_empty_and_admits_nobody() {
        let roster = HeroRoster::new();
        assert!(roster.is_empty());
        assert_eq!(roster.len(), 0);
        for name in ["player", "job", "tony", "loris"] {
            assert!(
                !roster.allows(name),
                "{name} must not be admitted by an unseeded roster"
            );
        }
    }

    #[test]
    fn writing_a_name_in_is_what_makes_the_join_check_pass() {
        let mut roster = HeroRoster::new();
        assert!(roster.allow("job"), "a name not there before");
        assert!(!roster.allow("job"), "writing it twice changes nothing");
        assert!(roster.allows("job"));
        assert!(!roster.allows("tony"));
        assert_eq!(roster.names().collect::<Vec<_>>(), ["job"]);
    }

    #[test]
    fn striking_a_name_out_takes_the_join_check_back() {
        let mut roster = HeroRoster::new();
        roster.allow("job");
        assert!(roster.forbid("job"));
        assert!(!roster.forbid("job"), "striking out twice changes nothing");
        assert!(!roster.allows("job"));
    }

    /// The roster is matched EXACTLY, the way `std::string`'s own `operator<` in the original's set
    /// matches. Nothing in the recon says the names are folded, so nothing here folds them.
    #[test]
    fn roster_names_are_matched_exactly() {
        let mut roster = HeroRoster::new();
        roster.allow("Job");
        assert!(roster.allows("Job"));
        assert!(!roster.allows("job"));
    }

    /// The singleton is the one `add_hero` will ask, and a test thread starts it empty.
    #[test]
    fn the_roster_singleton_starts_empty_and_remembers_what_is_written_to_it() {
        roster::reset();
        assert!(roster::peek(HeroRoster::is_empty));
        roster::with(|roster| roster.allow("loris"));
        assert!(roster::peek(|roster| roster.allows("loris")));
        roster::reset();
        assert!(!roster::peek(|roster| roster.allows("loris")));
    }

    #[test]
    fn a_fully_occupied_landing_patch_falls_back_to_the_nearest_free_hex() {
        // All of the landing patch [0, 1] is already claimed; the squad must still land, on the
        // nearest hex NOT in that patch (index 2).
        let grid = line_grid(5);
        let mut occupied = fresh(&grid);
        occupied.claim(0);
        occupied.claim(1);
        let squad = squad_of(&["a"]);
        let placed = land(&squad, &grid, &[0, 1], &mut occupied);
        assert_eq!(placed.len(), 1, "the squad must not be lost");
        assert_eq!(
            placed[0].hex, 2,
            "the nearest hex outside the claimed patch"
        );
    }
}
