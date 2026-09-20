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
use super::rng::Lehmer;
use super::spawn::Section;
use super::spawn_runtime::{draw_free_hex, Occupancy, PlacedCharacter};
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

/// ⭐ KDR-144: та же дверь, но по СТОРОНЕ СЛОВА записи реестра (младший байт, `sub_516670`) —
/// выделение носителя обязано видеть сторону, которую ему написала посадка, а она живёт в
/// слове, не в строке расстановки. Байт `4` — отряд игрока
/// ([`crate::logic::registry::TEAM_PLAYER_SQUAD`]).
#[must_use]
pub fn can_select_byte(team_byte: u8, possess_any: bool) -> bool {
    possess_any || team_byte == crate::logic::registry::TEAM_PLAYER_SQUAD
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

/// ⭐ KDR-144 (живой прогон 09.09 вечер-4): та же грубая сторона, но по СЛОВУ записи
/// (`sub_516670` = `byte [entity+8]`) — той, которую правят посадка (`sub_515A30`/`sub_518F80`:
/// ничейный носитель принимает сторону севшего) и приём в отряд. Строка [`side_of`] — второй
/// хозяин, и у машины, принявшей сторону отряда, он остаётся «none»/«enemy»: селектор курсора,
/// спрашивающий строку, не видел свою машину под курсором (seated-ветка `cmp eax,4` → Select
/// не срабатывал, клик по машине уходил в Landing).
#[must_use]
pub fn side_of_word(team_byte: u8) -> TargetSide {
    if team_byte == crate::logic::registry::TEAM_PLAYER_SQUAD {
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
    /// ⭐ **`R4a2`: НОМЕР СУЩНОСТИ тела этого бойца на ТЕКУЩЕЙ карте**, `None` — тела здесь нет.
    ///
    /// `[ДИЗ 0x516F35: mov [ecx+4], eax]` у оригинала боец отряда — это сама сущность: список
    /// `members` там не существует вовсе, отряд задан младшим байтом `0x04` слова записи
    /// (`sub_5287F0`). Порт тела между картами не переносит, поэтому список ему нужен, — а вот
    /// связывать его с телами ПОРЯДКОМ нельзя: номера переиспользуются
    /// (`[ДИЗ 0x516EB7..0x516ECC]`), и завербованный может получить номер меньше, чем у стартового
    /// бойца. Тогда обход выдал бы его раньше, а в `members` он по-прежнему последний, и позы
    /// уехали бы на соседа.
    ///
    /// ⚠️ **`R8`: номер больше НЕ «действителен ровно на одну карту».** Реестр живёт весь запуск
    /// (`crate::level::entities`), тело бойца переживает смену карты В СВОЁМ СЛОТЕ
    /// (`[ДИЗ 0x5107C0]` — `UsualLevelEnter` записи не пересоздаёт), и номер переезжает как есть:
    /// ставят его посадка (`level::scene::seat_bodies` через карту прохода) и вербовка
    /// (`ScriptWorld::squad_add`), а переприсвоения на загрузке больше нет — прежняя привязка
    /// `bind_squad_bodies` упразднена.
    pub body: Option<usize>,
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
            // Номера сущностей на момент формирования отряда ещё не выданы: их раздаёт реестр
            // уже посаженным телам. Ставит их посадка (`level::scene::seat_bodies` через
            // `PopulationAssembly::squad_member_bodies`).
            body: None,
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
    /// `poses` — тройки `(номер сущности, походка, стойка)`, по одной на отрядное тело карты.
    /// Каждый боец берёт позу СВОЕГО тела, [`SquadMember::body`], а не тела, стоящего на его месте
    /// в списке.
    ///
    /// ⛔ **Сшивка по порядку здесь была бы дефектом, а не стилем.** До `R4a2` тут стоял `zip`, и
    /// держался он на том, что список тел только рос: боец, вступивший позже, оказывался и в
    /// хвосте тел, и в хвосте [`Self::members`]. С `R4a1` номера ПЕРЕИСПОЛЬЗУЮТСЯ
    /// (`[ДИЗ 0x516EB7..0x516ECC]`), и завербованный может стоять в списке тел раньше стартового
    /// бойца — тогда `zip` увёз бы позы на соседа.
    ///
    /// Тройка про чужой номер игнорируется, боец без своего тела на этой карте оставляет прежнюю
    /// позу: рассинхрон не должен ни паниковать, ни молча сдвигать позы.
    ///
    /// ⛔ Вето `sub_514A70` («может ли это тело бежать») здесь НЕ применяется и применяться не
    /// должно: тут снимают состояние, а не назначают его. Вето живёт на другом конце переезда,
    /// там, где у прибывшего тела уже посчитан `can_run`
    /// (`crate::level::scene::PopulationPlacement::can_run`), — оно и гасит бег персонально
    /// перегруженному бойцу, молча заменяя бег шагом.
    pub fn adopt_poses<I: IntoIterator<Item = (usize, Gait, Stance)>>(&mut self, poses: I) {
        for (number, gait, stance) in poses {
            let Some(member) = self
                .members
                .iter_mut()
                .find(|member| member.body == Some(number))
            else {
                continue;
            };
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

    /// ⭐ KDR-147 P9 волна 2: отряд целиком в кусок `logic_players` сейва
    /// ([`crate::logic::saves::SaveSquad`]; проект
    /// `docs/superpowers/specs/2026-09-20-saves-design.md` §2.2, приёмка 3 §6 — вербовка
    /// переживает сейв/лоад). Все поля члены уже носят на себе, кроме ключей колонок
    /// `items`: в живом типе это `&'static str` из [`super::spawn::SPAWN_COLUMNS`], в файле
    /// — String; обратное сведение — [`Self::apply_saved`].
    #[must_use]
    pub fn saved(&self) -> crate::logic::saves::SaveSquad {
        crate::logic::saves::SaveSquad {
            members: self
                .members
                .iter()
                .map(|member| crate::logic::saves::SaveSquadMember {
                    person: member.person.clone(),
                    label: member.label.clone(),
                    items: member
                        .items
                        .iter()
                        .map(|(column, names)| ((*column).to_owned(), names.clone()))
                        .collect(),
                    gait: member.gait,
                    stance: member.stance,
                    body: member.body,
                })
                .collect(),
        }
    }

    /// Перезаписать отряд приехавшим из сейва — парная к [`Self::saved`]. Ключ колонки,
    /// которого нет в [`super::spawn::SPAWN_COLUMNS`], тихо выбрасывается: именем колонки
    /// расстановки может быть только она сама (файл шипнутых данных имеет ровно 15), всё
    /// прочее — порча сейва, которую молча носить нельзя.
    pub fn apply_saved(&mut self, saved: &crate::logic::saves::SaveSquad) {
        self.members = saved
            .members
            .iter()
            .map(|member| SquadMember {
                person: member.person.clone(),
                label: member.label.clone(),
                items: member
                    .items
                    .iter()
                    .filter_map(|(column, names)| {
                        let column = super::spawn::SPAWN_COLUMNS
                            .iter()
                            .find(|key| *key == column)?;
                        Some((*column, names.clone()))
                    })
                    .collect(),
                gait: member.gait,
                stance: member.stance,
                body: member.body,
            })
            .collect();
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

/// Сажает отряд на `grid`, разыгрывая каждому бойцу клетку по участку входа `landing_hexes`
/// (клетки точки перехода назначения — `transitions::CrossingPoints::hexes`) и угол.
///
/// # Контракт — что нужно знать вызывающему
///
/// * **Занятость.** Каждая выданная клетка помечается занятой в `occupied` до возврата. Вызывающий,
///   который делит одну [`Occupancy`] между `land` и
///   [`populate_into`](crate::logic::spawn_runtime::populate_into), никогда не увидит обычное
///   расставленное тело и бойца отряда на одной клетке. (Почему сама [`Occupancy`] — реконструкция,
///   а не снятый факт, написано в её доке.)
/// * **Генератор.** Тратится по два жребия на бойца: целочисленный поток на клетку, вещественный на
///   угол. Передавать надо ТОТ ЖЕ генератор, которым потом пойдёт расстановка, — у оригинала оба
///   обработчика тянут из одной пары слов `.data`.
/// * **Порядок относительно расстановки — забота вызывающего, не этой функции.** У единственного
///   настоящего вызывающего (`level::scene::load_population`) `land` идёт ПЕРВЫМ, до прохода
///   расстановки: `[ДИЗ]` `sub_54DD60` — событие пересадки отряда уходит на шину по `0x54E267`,
///   расстановка зовётся только по `0x54E294` (разбор — в доке `load_population`). Сама `land`
///   порядка не знает и знать не должна: она умеет ровно «не садиться на занятое», в какую бы
///   сторону ни шло вытеснение.
/// * **Пустой `landing_hexes`.** Бывает, когда у перехода нет известной точки прибытия
///   (`transitions::arrival` вернул `None` на односторонней заглушке) ИЛИ когда точка объявлена, а
///   сетка её клеток не несёт — второе уже поломка данных, и различать эти два случая обязан
///   вызывающий, у `land` для этого нет входа (`level::scene::load_population` шумит в диагностику).
///   Отряду всё равно надо куда-то сесть, поэтому каждый боец уходит на запасной путь
///   [`nearest_unclaimed_hexes`], привязанный к середине всей сетки. Жребий на пустом участке не
///   тратится вовсе ([`draw_free_hex`] на зоне из нуля клеток к генератору не обращается).
/// * **Переполнение и занятые клетки участка.** Когда отряд БОЛЬШЕ участка входа или в участке не
///   хватает СВОБОДНЫХ клеток, недостачу закрывают ближайшие ещё не занятые клетки сетки к середине
///   участка ([`nearest_unclaimed_hexes`]) — никого не сажают поверх соседа только потому, что
///   участок кончился или был занят заранее.
/// * ⛔ **Отряд МОЖЕТ вернуться неполным.** Ровно один случай: свободных клеток не осталось на ВСЕЙ
///   сетке. Тогда цикл обрывается, и в ответе меньше тел, чем в отряде — вызывающий обязан сравнить
///   длины и назвать потерянных (см. `[ВЫВ]` о полностью занятой сетке ниже). На шипнутых данных
///   недостижимо: любая сетка кратно больше любого отряда, который этот пакет собирает.
///
/// # Как устроено у оригинала
///
/// `[ДИЗ 0x5107C0…0x510A1E]` — обработчик события 1 (`UsualLevelEnter`, слот 1), тот самый, что
/// уровень рассылает по шине из `sub_54DD60:0x54E267`. Его цикл по бойцам — `0x510944…0x510A19`
/// (в конце `jmp 0x510944`), и на одно тело он делает ровно два обращения к генератору.
///
/// **Список клеток-кандидатов оригинал берёт из payload события** — это подтверждено байтами, а не
/// выведено по смыслу. В начале обработчика:
///
/// ```asm
/// 0x005107e8  mov edi, [ebp + 0x10]        ; третий аргумент обработчика — payload события
/// 0x005107eb  mov eax, [edi + 4]
/// 0x005107ee  cmp eax, [edi + 8]           ; «вектор пуст?» — начало против конца
/// 0x005107f1  lea ebx, [edi + 4]           ; ebx = &вектор клеток точки входа
/// ```
///
/// ⇒ `ebx` — **указатель на вектор клеток точки входа**, и именно он уходит в слот 8 первым
/// аргументом (`0x51097F`, ниже). Первым аргументом (`[ebp+8]`) `sub_515B80` читает пару
/// `{начало, конец}` вектора зоны — сходится с тем, что `0x5107EB` сравнивает `[edi+4]` и `[edi+8]`
/// того же вектора. То есть параметр `landing_hexes` порта — это ровно тот список, который передаёт
/// оригинал, а не догадка о нём.
///
/// **Клетка — слот 8, `sub_515B80`, тот же самый выбор, что и у обычной расстановки.** Аргументы
/// кладутся справа налево, поэтому ПОСЛЕДНИЙ `push` — это ПЕРВЫЙ аргумент:
///
/// ```asm
/// 0x0051096f  mov  eax, [ecx]
/// 0x00510971  call dword ptr [eax + 0xc]   ; слот 3 объекта ТЕЛА
/// 0x00510977  push eax                     ; ТРЕТИЙ аргумент = результат слота 3
/// 0x00510978  lea  eax, [ebp - 0x14]
/// 0x0051097b  push eax                     ; ВТОРОЙ аргумент = приёмник клетки
/// 0x0051097c  mov  eax, [esi + 0x20]       ; слот 8 = sub_515B80, «выбрать клетку зоны»
/// 0x0051097f  push ebx                     ; ПЕРВЫЙ аргумент = вектор клеток точки входа
/// 0x00510980  call eax
/// 0x00510982  test al, al
/// 0x00510984  je   0x510a81                ; не нашлось — уход на БРОСОК ИСКЛЮЧЕНИЯ, см. ниже
/// ```
///
/// ⛔ **`je 0x510a81` — это не «пропустить тело», это падение обработчика.** По этой метке лежит:
///
/// ```asm
/// 0x00510ac4  call 0x403b20                ; сборка исключения mll::debug
/// 0x00510ad9  mov  [ebp - 0x6c], 0x6821b0
/// 0x00510ae0  call 0x63fb92                ; _CxxThrowException
/// 0x00510ae5  cc                           ; int3 — возврата нет
/// ```
///
/// `[ДАН]` строка сообщения — `0x68FC3C` `'UsualLevelEnter: '`, и ссылается она ровно на
/// `sub_5107C0`. ⇒ движок считает «клетка для бойца не нашлась» **невозможным состоянием данных**,
/// а не рабочей веткой: он не сажает бойца никуда и не идёт дальше по отряду, он валит обработчик.
///
/// **Угол — один бросок ВЕЩЕСТВЕННОГО потока, шаг генератора вписан прямо в тело:**
///
/// ```asm
/// 0x0051098a  mov   eax, [0x702b4c]        ; состояние ВЕЩЕСТВЕННОГО потока
/// 0x00510990  mov   ecx, 0xadc8            ; q = 44488
/// 0x00510999  imul  eax, eax, 0xd47        ; r = 3399
/// 0x0051099f  imul  esi, esi, 0xbc8f       ; a = 48271   — разложение Шрейга
/// 0x005109d7  mov   [0x702b4c], esi        ; новое состояние
/// 0x005109cd  lea   eax, [esi - 1]
/// 0x005109d4  cvtdq2ps xmm0, xmm0          ; (состояние − 1) как float
/// 0x005109dd  mulss xmm0, [0x702b50]       ; × 2^-31
/// 0x005109e9  mulss xmm0, [0x684a04]       ; × константа
/// 0x005109f6  movss [esp], xmm0            ; ← это и есть УГОЛ
/// 0x00510a01  call  dword ptr [edx + 0x2c] ; слот 11 — поставить на клетку с углом
/// ```
///
/// `[ДАН]` обе константы прочитаны из образа, а не из псевдокода: `0x702B50` = `0x30000000` =
/// 2⁻³¹ (множитель вещественного жребия, он же [`crate::logic::rng::Lehmer::next_f32`]),
/// `0x684A04` = `0x40C90FDB` = `6.2831855` — **2π в одинарной точности**.
///
/// `[ВЫВ]` ⇒ **угол = один вещественный жребий × 2π, то есть полный оборот в радианах.** Шаги
/// `0x5109B8…0x5109D7` — это ровно то, что уже делает `Lehmer::next_f32` (шаг вещественного потока
/// и `(состояние − 1) × 2⁻³¹`), поэтому арифметика здесь не переписана, а вызвана.
///
/// **Порядок жребиев на одно тело: сначала клетка** (целочисленный поток, внутри
/// [`draw_free_hex`]), **потом угол** (один вещественный). Тот же порядок, что у обычной
/// расстановки (`spawn_runtime::populate_into`: клетка, затем `resolve_direction`).
///
/// ⚠️ **Где проходит граница доказанного.** Дифф-оракла на сам `sub_5107C0` нет. Правота ВЫБОРА
/// клетки доказана исполнением байтов — золотая таблица `oracle/gold/spawn_cell_draw.tsv`, задача
/// `U2`, порт сошёлся на всех 39 строках, — а то, что обработчик пересадки тянет ровно два жребия
/// и именно в этом порядке, снято дизассемблером по адресам выше и оракулом не подтверждено.
///
/// # Что здесь — решение ПОРТА, а не оригинала
///
/// * `[ВЫВ]` **Перевод в градусы.** Оригинал кладёт в слот 11 радианы; порт хранит угол тела в
///   ГРАДУСАХ (`PlacedCharacter::facing_degrees`), поэтому после умножения на 2π стоит
///   `to_degrees()`. Этого шага у оригинала нет — он целиком про представление угла в порте.
///   Величина `next_f32()` замкнута сверху на `1.0` (это свойство самого оригинала, разобрано в
///   доке `next_f32`), так что угол лежит в `[0°, 360°]` с ЗАКРЫТЫМ верхом; 360° и 0° — один и
///   тот же поворот, ничего здесь не заворачивается.
/// * `[ВЫВ]` **Ширина проверки «клетка свободна» — «только центр».** Третий аргумент слота 8, тот
///   самый, что решает ширину проверки, оригинал НЕ берёт из константы: он спрашивает его у самого
///   тела — `[ДИЗ 0x510971 call dword ptr [eax + 0xc]` (слот 3 объекта тела), `0x510977 push eax]`.
///   Чем этот слот заряжен у человека, из снятого куска не видно, поэтому порт передаёт
///   [`LANDING_TEST_RINGS`] = `0` («свободна ли одна центральная клетка»), и это `[ВЫВ]`, а не
///   прочитанный факт. Наблюдаемое поведение при этом совпадает: у человека след — одна клетка,
///   обходить нечего. ⛔ Если разведка доберётся до слота 3 и он окажется чем-то другим, менять
///   надо здесь.
///   ⚠️ **Единицы у порта и у оригинала РАЗНЫЕ, и число совпадать не обязано.**
///   [`LANDING_TEST_RINGS`] — это ЧИСЛО КОЛЕЦ следа, и `0` значит «только центральная клетка».
///   У оригинала на этом месте КОД РАЗМЕРА, и «только центр» там — литерал `4` (таблица кодов и
///   разбор `sub_55CB70` — в доке [`draw_free_hex`]). Смысл один, шкалы две; читатель, сверившийся
///   с той таблицей, не должен решить, что порт передаёт что-то другое.
/// * `[ВЫВ]` **Запасной путь, когда клетки не нашлось.** Оригинал по `je 0x510a81` **бросает
///   исключение и падает** (`0x510AE0 _CxxThrowException`, `0x510AE5 int3`; строка `0x68FC3C`
///   `'UsualLevelEnter: '`) — для движка это невозможное состояние данных, а не рабочая ветка.
///   Порт выбирает ТРЕТЬЕ: сажает бойца на ближайшую незанятую клетку от середины участка
///   ([`nearest_unclaimed_hexes`]), угол ему берётся тем же жребием. Обоснование именно поэтому и
///   сильное, а не натянутое: у порта здесь ровно два варианта повторить оригинал — потерять бойца
///   отряда при переходе между картами или уронить игру, — и оба недопустимы. У оригинала случай не
///   встречается вовсе: участок входа шире любого отряда, который этот пакет когда-либо собирает.
/// * `[ВЫВ]` **Полностью занятая сетка обрывает посадку, и остаток отряда НЕ приезжает.** Это
///   отдельное решение порта, а не следствие предыдущего: когда свободна не «клетка участка», а
///   вообще ни одна клетка сетки, сажать бойца некуда, и дальше по отряду будет ровно то же самое.
///   Порт выходит из цикла вместо того, чтобы выдумывать клетку или сажать двоих на одну. Оригинал
///   до этого состояния не доживает — он уже бросил исключение строкой выше. Вызывающий обязан
///   сравнить длины и НАЗВАТЬ потерянных (`level::scene::load_population` это делает); молча
///   растворяться в сводке они не должны. На шипнутых данных недостижимо.
#[must_use]
pub fn land(
    squad: &Squad,
    grid: &Grid,
    landing_hexes: &[usize],
    occupied: &mut Occupancy,
    rng: &mut Lehmer,
) -> Vec<PlacedCharacter> {
    if squad.is_empty() {
        return Vec::new();
    }
    let anchor = centroid(grid, landing_hexes);
    let mut placed: Vec<PlacedCharacter> = Vec::with_capacity(squad.len());
    for member in &squad.members {
        // Слот 8 оригинала (`sub_515B80`) — ровно та же функция, что выбирает клетку обычному
        // расставляемому телу. `landing_hexes` — тот же вектор клеток точки входа, что оригинал
        // кладёт ей первым аргументом (`[ДИЗ 0x5107F1]`, `[ДИЗ 0x51097F]`); `LANDING_TEST_RINGS` —
        // решение порта на месте третьего аргумента (см. док выше, почему `0`).
        let hex = match draw_free_hex(landing_hexes, occupied, rng, grid, LANDING_TEST_RINGS) {
            Some(hex) => hex,
            // `[ВЫВ]` запасной путь порта: оригинал по `je 0x510a81` бросил бы исключение и упал
            // (`0x510AE0`, `0x510AE5 int3`). Разбор — в доке выше.
            None => match nearest_unclaimed_hexes(grid, anchor, occupied, 1).first() {
                Some(&borrowed) => borrowed,
                // `[ВЫВ]` ОТДЕЛЬНОЕ решение порта: свободных клеток не осталось на ВСЕЙ сетке.
                // Сажать некуда, дальше по отряду будет то же самое — выходим, и остаток отряда
                // НЕ ПРИЕЗЖАЕТ. Вызывающий обязан сравнить длины и назвать потерянных
                // (`level::scene::load_population` это делает). Разбор — в доке выше.
                None => break,
            },
        };
        occupied.claim(hex);
        // `0x51098A…0x5109F6`: один бросок ВЕЩЕСТВЕННОГО потока × 2π (`0x684A04` = `0x40C90FDB`).
        // `to_degrees` — шаг ПОРТА: оригинал отдаёт слоту 11 радианы, `PlacedCharacter` хранит
        // градусы. Это готовый угол, а НЕ час циферблата: пропустить его через
        // `facing::facing_degrees_from_clock_hour` значило бы прочитать его как деления часов.
        let facing_degrees = (rng.next_f32() * std::f32::consts::TAU).to_degrees();
        placed.push(PlacedCharacter {
            person: member.person.clone(),
            section: Section::People,
            hex,
            position: grid.hexes[hex].center,
            facing_degrees,
            team: PLAYER_TEAM.to_owned(),
            label: member.label.clone(),
            // Отряд не из строки таблицы: зоны у него нет, а `record == 0` ниже — тот самый
            // признак «строки не было», по которому смерть не ищет счётчик.
            zone: String::new(),
            record: 0,
            items: member.items.clone(),
        });
    }
    placed
}

/// Ширина проверки «клетка свободна», с которой [`land`] зовёт [`draw_free_hex`]: `0` — «свободна
/// ли ОДНА центральная клетка». `[ВЫВ]`: у оригинала это третий аргумент слота 8, и берётся он не
/// из константы, а из слота 3 самого тела (`[ДИЗ 0x510971]`, `[ДИЗ 0x510977]`); чем тот заряжен у
/// человека — не прочитано. Разбор в доке [`land`], раздел «Что здесь — решение порта».
const LANDING_TEST_RINGS: usize = 0;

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
/// squad this module ever forms). [`land`] asks for ONE hex at a time and reads an empty answer as
/// "the grid is full": it stops seating, and the rest of the squad does not arrive (its own doc,
/// `[ВЫВ]` про полностью занятую сетку). Neither side panics and neither fabricates a hex that
/// does not exist.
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
            zone: String::new(),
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
    /// Обе оси, точными значениями, и адресно — сдвиг на соседа тест не переживёт.
    #[test]
    fn adopt_poses_takes_both_axes_in_member_order() {
        let mut squad = squad_of(&["player", "job", "tony"]);
        squad.adopt_poses([
            (1, Gait::Run, Stance::SimpleStand),
            (2, Gait::Walk, Stance::Crouch),
            (3, Gait::Run, Stance::GuardStand),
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

    /// Рассинхрон не должен ни паниковать, ни сдвигать позу на соседа: поза чужого номера
    /// отбрасывается, боец без своей позы остаётся при прежней.
    #[test]
    fn adopt_poses_zips_rather_than_indexes() {
        let mut squad = squad_of(&["player", "job"]);
        squad.adopt_poses([(1, Gait::Run, Stance::Crouch)]);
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
            (1, Gait::Run, Stance::SimpleStand),
            (2, Gait::Walk, Stance::Crouch),
        ]);
        assert_eq!(
            (squad.members[0].gait, squad.members[0].stance),
            (Gait::Run, Stance::SimpleStand)
        );
        assert_eq!(
            squad.len(),
            1,
            "поза чужого номера не имеет права завести бойца"
        );
    }

    /// ⭐ **`R4a2`: поза уезжает по НОМЕРУ тела, а не по месту бойца в списке.**
    ///
    /// `[ДИЗ 0x516EB7..0x516ECC]` добавление отдаёт первый свободный слот, поэтому завербованный
    /// может занять номер МЕНЬШЕ, чем у стартового бойца, — а в [`Squad::members`] он всё равно
    /// последний. Тела при этом выдаются обходом реестра, то есть по возрастанию номера
    /// (`GameScene::squad_body_indices`).
    ///
    /// ⛔ **КРАСНЕЕТ на сшивке по порядку.** Здесь `player` стоит в теле `7`, а вступивший позже
    /// `job` — в теле `2`; обход выдаст пары в порядке `2, 7`, и `zip` по списку бойцов вручил бы
    /// позу `job`'а игроку.
    #[test]
    fn adopt_poses_binds_by_entity_number_not_by_member_order() {
        let mut squad = squad_numbered(&[("player", 7), ("job", 2)]);
        // Порядок обхода реестра: возрастание номера слота.
        squad.adopt_poses([
            (2, Gait::Walk, Stance::Crouch),
            (7, Gait::Run, Stance::SimpleStand),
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
            ],
            "позы уехали на соседа: сшивка идёт по порядку, а не по номеру тела"
        );
    }

    /// Боец, чьего тела на этой карте нет вовсе, позу не теряет и чужую не забирает.
    #[test]
    fn a_member_without_a_body_on_this_map_keeps_its_pose() {
        let mut squad = Squad {
            members: vec![SquadMember {
                person: "player".to_owned(),
                label: "lbl".to_owned(),
                items: Vec::new(),
                gait: Gait::Walk,
                stance: Stance::SimpleStand,
                body: None,
            }],
        };
        squad.adopt_poses([(1, Gait::Run, Stance::Crouch)]);
        assert_eq!(
            (squad.members[0].gait, squad.members[0].stance),
            (Gait::Walk, Stance::SimpleStand)
        );
    }

    // -----------------------------------------------------------------------------------------
    // land -- mutation: N members must take N DISTINCT hexes, in squad order
    // -----------------------------------------------------------------------------------------

    /// Отряд, чьи бойцы связаны с телами номерами `1, 2, 3, …` — то есть порядок и номера
    /// СОВПАДАЮТ. Ровно тот случай, на котором сшивка по порядку выглядит рабочей.
    fn squad_of(names: &[&str]) -> Squad {
        squad_numbered(
            &names
                .iter()
                .enumerate()
                .map(|(index, name)| (*name, index + 1))
                .collect::<Vec<_>>(),
        )
    }

    /// Отряд с ЯВНО заданными номерами тел.
    fn squad_numbered(members: &[(&str, usize)]) -> Squad {
        Squad {
            members: members
                .iter()
                .map(|(name, number)| SquadMember {
                    person: (*name).to_owned(),
                    label: "lbl".to_owned(),
                    items: Vec::new(),
                    gait: Gait::Walk,
                    stance: Stance::SimpleStand,
                    body: Some(*number),
                })
                .collect(),
        }
    }

    fn fresh(grid: &Grid) -> Occupancy {
        Occupancy::new(grid.hexes.len())
    }

    /// Генератор с известными состояниями обоих потоков — те же числа во всех проверках ниже, у
    /// которых сам жребий не в предмете, но `land` его теперь требует (`U5`).
    fn stream() -> crate::logic::rng::Lehmer {
        crate::logic::rng::Lehmer::with_states(20_140, 9_001)
    }

    #[test]
    fn each_member_gets_its_own_hex_of_the_patch_and_the_squads_own_order() {
        let grid = line_grid(6);
        let squad = squad_of(&["a", "b", "c"]);
        let placed = land(&squad, &grid, &[3, 4, 5], &mut fresh(&grid), &mut stream());
        let hexes: BTreeSet<usize> = placed.iter().map(|body| body.hex).collect();
        assert_eq!(
            hexes,
            BTreeSet::from([3, 4, 5]),
            "три бойца обязаны разобрать три клетки участка — какие кому, решает жребий"
        );
        assert_eq!(
            placed
                .iter()
                .map(|body| body.person.as_str())
                .collect::<Vec<_>>(),
            ["a", "b", "c"],
            "порядок ТЕЛ в списке — порядок отряда, жребий его не трогает"
        );
    }

    #[test]
    fn landing_a_body_sets_team_and_the_hexs_own_position() {
        let grid = line_grid(2);
        let squad = squad_of(&["a"]);
        // Участок из одной клетки: `Lehmer::next_below(1)` жребия не тратит, так что клетка здесь
        // известна заранее и проверка про место, а не про жребий.
        let placed = land(&squad, &grid, &[1], &mut fresh(&grid), &mut stream());
        assert_eq!(placed[0].team, PLAYER_TEAM);
        assert_eq!(placed[0].hex, 1);
        assert_eq!(placed[0].position, grid.hexes[1].center);
        assert_eq!(placed[0].section, Section::People);
    }

    /// `U5`: приехавший боец **больше не** берёт угол «нет данных о направлении» — у оригинала
    /// обработчик пересадки бросает вещественный жребий и умножает его на 2π
    /// (`[ДИЗ 0x51098A…0x5109F6]`). Проверка стоит здесь, потому что до 2026-08-22 этот же тест
    /// утверждал ОБРАТНОЕ (угол равен сентинелу `resolve_direction("")`), и пусть в истории файла
    /// будет видно, что смена — намеренная, а не соскок.
    #[test]
    fn a_landed_bodys_facing_is_a_full_turn_draw_and_not_the_no_direction_default() {
        use crate::logic::rng::Lehmer;
        use crate::logic::spawn_runtime::resolve_direction;

        let grid = line_grid(2);
        let squad = squad_of(&["a"]);

        let mut rng = Lehmer::with_states(1, 777);
        let landed = land(&squad, &grid, &[1], &mut fresh(&grid), &mut rng);

        let mut reference = Lehmer::with_states(1, 777);
        assert_eq!(
            landed[0].facing_degrees,
            (reference.next_f32() * std::f32::consts::TAU).to_degrees(),
            "угол обязан быть ровно броском вещественного потока на полный оборот"
        );

        // ⚠️ Эта строка покраснеть НЕ МОЖЕТ и держится не ради ловли: угол по построению лежит в
        // `[0, 360]`, а сентинел `resolve_direction("")` — это `0.0`, который порт трактует как
        // «нет данных о направлении», и путь к нему из `land` закрыт. Строка стоит затем, чтобы в
        // истории файла было видно СМЕНУ УТВЕРЖДЕНИЯ: до 2026-08-22 здесь стояло `assert_eq!` с
        // тем же `no_data`. Ловит `assert_eq!` выше.
        let no_data = resolve_direction("", &mut Lehmer::new(7));
        assert_ne!(
            landed[0].facing_degrees, no_data,
            "до U5 здесь стояло равенство; теперь угол приходит из жребия, а не из сентинела"
        );
    }

    #[test]
    fn an_empty_squad_lands_nobody() {
        let grid = line_grid(3);
        assert!(land(
            &Squad::default(),
            &grid,
            &[0, 1],
            &mut fresh(&grid),
            &mut stream()
        )
        .is_empty());
    }

    #[test]
    fn more_hexes_than_the_squad_leaves_the_extra_hexes_unused() {
        let grid = line_grid(6);
        let squad = squad_of(&["a"]);
        let mut occupied = fresh(&grid);
        let placed = land(&squad, &grid, &[2, 3, 4, 5], &mut occupied, &mut stream());
        assert_eq!(placed.len(), 1);
        assert!(
            [2, 3, 4, 5].contains(&placed[0].hex),
            "одинокий боец берёт ОДНУ клетку участка — какую, решает жребий"
        );
        let still_free = [2, 3, 4, 5]
            .into_iter()
            .filter(|&hex| occupied.is_free(hex))
            .count();
        assert_eq!(
            still_free, 3,
            "остальные три клетки участка обязаны остаться свободными"
        );
    }

    #[test]
    fn overflow_fills_the_shortfall_with_distinct_nearby_hexes() {
        // 5 hexes on a line 10 apart; a 4-member squad against a 2-hex patch [0, 1] must borrow 2
        // more, and the nearest unclaimed ones (by distance to the patch's own centroid, 5.0) are
        // 2 and then 3 or 4 -- whichever, they must be DISTINCT from each other and from [0, 1].
        let grid = line_grid(5);
        let squad = squad_of(&["a", "b", "c", "d"]);
        let placed = land(&squad, &grid, &[0, 1], &mut fresh(&grid), &mut stream());
        let hexes: BTreeSet<usize> = placed.iter().map(|body| body.hex).collect();
        assert_eq!(hexes.len(), 4, "no member may share a hex with another");
        assert!(hexes.contains(&0) && hexes.contains(&1));
    }

    #[test]
    fn overflow_prefers_the_hex_nearest_the_landing_patchs_centroid() {
        // Участок — одна клетка 0 (x=0), её берёт первый боец (жребий на участке из одной клетки
        // не бросается вовсе). Второму клетки в участке уже нет, и запасной путь обязан выдать
        // БЛИЖАЙШУЮ к середине участка — индекс 1 (x=10), а не индекс 4 (x=40).
        let grid = line_grid(5);
        let squad = squad_of(&["a", "b"]);
        let placed = land(&squad, &grid, &[0], &mut fresh(&grid), &mut stream());
        assert_eq!(placed[0].hex, 0);
        assert_eq!(placed[1].hex, 1);
    }

    #[test]
    fn a_distance_tie_is_broken_by_ascending_grid_index() {
        // Hex 1 (x=10) is the landing patch; hexes 0 (x=0) and 2 (x=20) are EXACTLY equidistant
        // from it. The lower index must win, deterministically.
        let grid = line_grid(3);
        let squad = squad_of(&["a", "b"]);
        let placed = land(&squad, &grid, &[1], &mut fresh(&grid), &mut stream());
        assert_eq!(placed[1].hex, 0, "hex 0 must win the tie over hex 2");
    }

    #[test]
    fn no_landing_hexes_at_all_falls_back_to_the_whole_grids_centroid() {
        let grid = line_grid(5); // centroid x = 20.0 -> nearest hex is index 2 (x=20)
        let squad = squad_of(&["a"]);
        let placed = land(&squad, &grid, &[], &mut fresh(&grid), &mut stream());
        assert_eq!(placed[0].hex, 2);
    }

    /// Тот же вход И ТО ЖЕ состояние генератора — тот же ответ. С `U5` вторая половина условия
    /// перестала быть тавтологией: `land` тянет жребии, и повторяемость держится ровно на том,
    /// что генератор заводят в одну и ту же позу.
    #[test]
    fn landing_is_deterministic_for_the_same_inputs_and_the_same_generator_pose() {
        let grid = line_grid(9);
        let squad = squad_of(&["a", "b", "c", "d", "e"]);
        let first = land(&squad, &grid, &[0, 1], &mut fresh(&grid), &mut stream());
        let second = land(&squad, &grid, &[0, 1], &mut fresh(&grid), &mut stream());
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
        let placed = land(&squad, &grid, &[1, 2], &mut occupied, &mut stream());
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
        let placed = land(&squad, &grid, &[0, 1], &mut occupied, &mut stream());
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

    // -----------------------------------------------------------------------------------------
    // U5: клетка и угол приехавшего тела — ЖРЕБИЙ (`[ДИЗ 0x51096F…0x5109F6]`, разбор в доке
    // [`land`]). Три проверки: клетка зависит от генератора, угол зависит от генератора и лежит
    // в круге, и порядок жребиев на одно тело — сначала клетка, потом угол.
    // -----------------------------------------------------------------------------------------

    /// Порядковая выдача («голова списка свободных») дала бы на всех состояниях генератора ОДНУ
    /// и ту же клетку. Жребий обязан давать разные.
    #[test]
    fn the_landing_hex_is_drawn_rather_than_taken_off_the_head_of_the_patch() {
        use crate::logic::rng::Lehmer;

        let grid = line_grid(40);
        let patch: Vec<usize> = (0..30).collect();
        let squad = squad_of(&["a"]);

        let mut seen: BTreeSet<usize> = BTreeSet::new();
        for state in 1..40u32 {
            let mut rng = Lehmer::with_states(state.wrapping_mul(7919), 1);
            let placed = land(&squad, &grid, &patch, &mut fresh(&grid), &mut rng);
            assert_eq!(placed.len(), 1);
            assert!(
                patch.contains(&placed[0].hex),
                "клетка обязана быть из участка входа"
            );
            seen.insert(placed[0].hex);
        }
        assert!(
            seen.len() > 1,
            "клетка не зависит от генератора — это порядковая выдача, а не жребий: {seen:?}"
        );
    }

    /// Угол берётся из ВЕЩЕСТВЕННОГО потока, значит зависит только от него: участок здесь из одной
    /// клетки, и целочисленный жребий на нём не тратится вовсе (`Lehmer::next_below(1)`).
    #[test]
    fn the_landing_facing_is_drawn_from_the_real_stream_and_stays_inside_the_circle() {
        use crate::logic::rng::Lehmer;

        let grid = line_grid(4);
        let squad = squad_of(&["a"]);

        let mut seen: BTreeSet<u32> = BTreeSet::new();
        for state in 1..40u32 {
            let mut rng = Lehmer::with_states(1, state.wrapping_mul(104_729));
            let placed = land(&squad, &grid, &[1], &mut fresh(&grid), &mut rng);
            let angle = placed[0].facing_degrees;
            assert!((0.0..=360.0).contains(&angle), "угол вне круга: {angle}");
            seen.insert(angle.to_bits());
        }
        assert!(
            seen.len() > 1,
            "угол не зависит от генератора — это по-прежнему постоянная: {seen:?}"
        );
    }

    /// Порядок жребиев на ОДНО тело: сначала целочисленные (клетка, внутри `draw_free_hex`), потом
    /// ровно один вещественный (угол). Сверяется генератор ЦЕЛИКОМ — оба потока, — так что лишний
    /// или пропущенный жребий любого из двух видов эту проверку роняет.
    #[test]
    fn a_body_spends_the_hex_draw_first_and_then_exactly_one_angle_draw() {
        use crate::logic::rng::Lehmer;
        use crate::logic::spawn_runtime::draw_free_hex;

        let grid = line_grid(16);
        let patch: Vec<usize> = (0..8).collect();
        let squad = squad_of(&["a", "b", "c"]);

        let mut rng = Lehmer::with_states(12_345, 6_789);
        let placed = land(&squad, &grid, &patch, &mut fresh(&grid), &mut rng);
        assert_eq!(placed.len(), 3);

        let mut reference = Lehmer::with_states(12_345, 6_789);
        let mut occupied = fresh(&grid);
        for body in &placed {
            let hex = draw_free_hex(&patch, &occupied, &mut reference, &grid, 0)
                .expect("участок входа не исчерпан");
            occupied.claim(hex);
            let angle = (reference.next_f32() * std::f32::consts::TAU).to_degrees();
            assert_eq!(body.hex, hex, "клетка тела {}", body.person);
            assert_eq!(body.facing_degrees, angle, "угол тела {}", body.person);
        }
        assert_eq!(
            rng, reference,
            "оба потока обязаны стоять там же, где у образца: жребиев ровно столько и в том же \
             порядке"
        );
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
        let placed = land(&squad, &grid, &[0, 1], &mut occupied, &mut stream());
        assert_eq!(placed.len(), 1, "the squad must not be lost");
        assert_eq!(
            placed[0].hex, 2,
            "the nearest hex outside the claimed patch"
        );
    }
}
