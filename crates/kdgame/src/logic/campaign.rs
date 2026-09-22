//! The campaign: episode, phase, the level's exit table and the list of FORBIDDEN levels.
//!
//! ≙ the campaign half of `SpawnDetail::UsualSpawner`, the singleton `dword_70FD74` (created by
//! `sub_549A90`, ctor `sub_548F90`, 0x70 bytes, vtable `0x692A8C`, 13 slots). Recon:
//! `docs/audit/recon-script-06-campaign.md` — §1 for the slot table, §4.2 for this field layout,
//! `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md` §3.2 for the phase reset.
//! Task C3 of `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`.
//!
//! # ⭐ There is no "level is available" flag. There is a list of FORBIDDEN levels
//!
//! `[ПСК+ДИЗ]` `sub_549CF0` (slot 10, `SetLevelEnabled(name, enabled)`) erases every occurrence of
//! `name` from a global `std::vector<std::string>` (`dword_70FD80` begin / `dword_70FD84` end /
//! `dword_70FD88` capacity) and, when `enabled == 0`, pushes it back on. So a level is forbidden by
//! being PRESENT in the list. `sub_548F90` never touches that vector — it lives in BSS and
//! constructs only the eight `exit[]` strings (`+4…+99`) and the "came from" string at `+100`
//! (`[ДИЗ 0x548FED]`, see [`Campaign::current_level`]'s field doc) — ⇒ on a new game the list is
//! EMPTY and every exit `levels.txt` names is open.
//!
//! `[ДАН]` The shipped campaign agrees: the only `disable_level` that fires early is
//! `__sys.act:591` `strigger start_skycity = context(hall,0) : … & disable_level(spaceport)`, plus
//! the monorail/airbus airlocks (`_monorail.act`, `_airbus.act`) which open and close their exits by
//! a turn counter inside the level. Nothing in the data ever needed a level to start closed.
//!
//! # Why this is its own singleton and not a field of `PolRuntime`
//!
//! In the original these are TWO different globals — the spawner `dword_70FD74` and the quest
//! server `dword_711328` — and different subsystems ask them. The transition screen and the level
//! loader ask the SPAWNER (`sub_526E50` recomputes the joint grid, `sub_566740` answers "may the
//! party leave"), never the script engine; only the acts and `ContextCondition` reach the spawner
//! through the script side. Folding the two into one object would force the transition screen to go
//! through the script engine, which the original never does. Contract §3.
//!
//! # What this module deliberately does NOT do
//!
//! `sub_549CF0` does TWO things: it edits the list AND it immediately rewrites the bit mask of the
//! current map's active exit zones (`cur = *(dword_70FC4C + 16)`, then
//! `sub_534040(dword_70FC4C, enabled ? cur | mask : ~mask & cur)`). Only the first half is here.
//! The mask belongs to the LEVEL and this object is a global, so the second half is performed by the
//! act, which calls [`crate::logic::pol::world::ScriptWorld::refresh_exit_mask`] straight after
//! [`Campaign::set_level_enabled`] (contract §3). ⚠️ **Both halves are mandatory**: with only the
//! list edit the airlock in `_monorail.act` would not shut until the next time the map is loaded,
//! and the recon calls that out by name.

use super::alignment::Relation;
use super::levels::{LevelTable, SLOTS};
use std::cell::RefCell;

/// The literal `levels.txt` writes in an empty slot. `[ПСК]` `sub_5498A0` compares against it
/// explicitly, beside the empty-string test, so both spellings mean "no exit here".
pub const NO_EXIT: &str = "none";

/// The campaign's global state: what survives a level change and goes into the `logic_spawner`
/// chunk of a save.
///
/// ≙ the fields of `UsualSpawner` plus the three globals it reads and writes. The save chunk
/// `sub_54AE70` (slot 1) writes them in this order: episode, phase, current level, the eight exits,
/// the difficulty, then the count of forbidden levels and their names — which is the recon's own
/// proof of what "survives a level" means here (`recon-script-06` §Q5).
///
/// ⚠️ Difficulty (`dword_70FD70`, slots 5/6) is NOT here. It is `game.type` from the config and has
/// nothing to do with the campaign; the port already reads it elsewhere.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Campaign {
    /// `dword_70FD6C`. Written ONLY out of `levels.txt`, by [`Campaign::enter_level`]: there is no
    /// act that sets an episode (`recon-script-06` §Q4).
    episode: i32,
    /// `dword_70FD68`. Written by the act `phase(N)` (slot 3, `sub_54BFD0`) and reset to 0 by
    /// [`Campaign::enter_level`] when the episode changes.
    phase: i32,
    /// The name of the level the campaign is on.
    ///
    /// ⛔ **Подпись «`spawner+100`» ВЫЧЕРКНУТА 2026-08-22 (задача `U9`) — она была неверна.**
    /// `[ДИЗ 0x548FE0…0x549009]` конструктор спавнера: `lea ecx,[ebx+0x64]` (= `this+100`),
    /// `push 0x70FD8C`, `call [0x681778]` — поле `+100` **присваивается из `unk_70FD8C`**, и тут же
    /// `mov ecx,0x70FD8C` / `call [0x681AD0]` его очищает. `unk_70FD8C` пишут слоты 7/8 при уходе
    /// с карты. `[ДИЗ 0x54DF89 lea edi,[ebx+0x64]` → `0x54E106 push 0x692AF4` (`"> с уровня <"`)
    /// → `0x54E113 push edi]` — `sub_54DD60` печатает именно это поле после слов «с уровня».
    /// ⇒ **`spawner+100` — это уровень, С КОТОРОГО пришли.** У порта он лежит в
    /// [`Campaign::pending_entry`] (`unk_70FD8C`), так что расходилась только ПОДПИСЬ,
    /// поведение менять не пришлось. Отчёт — `docs/audit/2026-08-22-entry-branches.md`, §1.
    ///
    /// Это поле пишет только [`Campaign::enter_level`] — именем уровня, на который вошли.
    current_level: String,
    /// `spawner+4 … +99` — the eight `exit_N` cells of the current level's `levels.txt` row, read
    /// by `sub_54B930` into the spawner's own strings.
    exits: [String; SLOTS],
    /// `dword_70FD80 … +88` — the FORBIDDEN levels, in insertion order. Empty on a new game.
    blocked: Vec<String>,
    /// `unk_70FD8C` — the level the party is coming FROM, set by slots 7/8 just before the level
    /// change and consumed by the next spawner's constructor as the key for the `entry_N` lookup.
    pending_entry: Option<String>,
    /// Relations the script has set, in the order it set them.
    ///
    /// Not a field of the original: there the faction manager `sub_576080()` is itself global and
    /// simply keeps them (`recon-script-06` §Q5 — "отношения переживают уровень"). The port
    /// re-reads `Scripts/Logic/alignment.txt` on every level load, so the overrides have to be
    /// replayed on top of the freshly parsed table; keeping the log here is what makes that
    /// possible. Contract §4. The setter that fills it belongs to task C1 and the replay to C4.
    alignment_overrides: Vec<(String, String, Relation)>,
    /// ⭐ Рантайм-контейнеры `EnemyDetector` (синглтон `dword_710E5C`, писатель `sub_575330`):
    /// «убил члена фракции → вся фракция враг». У оригинала это СОСТОЯНИЕ ВТОРОГО синглтона
    /// рядом с менеджером фракций — переживает уровень и пишется в сейв отдельным куском
    /// `logic_enemy_detector`; порт держит его здесь по той же причине, что и overrides:
    /// тот же синглтон, то же время жизни, тот же кусок сейва.
    /// Читатели — [`crate::level::scene::GameScene::is_hostile_to_player`] и
    /// [`crate::level::scene::GameScene::hostile_between`].
    enemy_detector: crate::logic::alignment::RuntimeEnemies,
}

impl Campaign {
    /// A campaign at the start of a new game: episode 0, phase 0, no level, no forbidden levels.
    ///
    /// ≙ `sub_548F90`, which constructs the eight exit strings and the "came from" string at
    /// `+100` (NOT `current_level` — `U9` 2026-08-22) and leaves the BSS vector of forbidden
    /// levels untouched — i.e. empty.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    // -- phase and episode ---------------------------------------------------

    /// Slot 2, `GetPhase()` `0x549F30` — `return dword_70FD68`. Read by `ContextCondition`
    /// (`sub_62EB50`) as the second argument of `context(level, N)`.
    #[must_use]
    pub const fn phase(&self) -> i32 {
        self.phase
    }

    /// Slot 3, `SetPhase(n)` `0x54BFD0` — `dword_70FD68 = n`, then the spawner event #2.
    ///
    /// ⚠️ **Assignment, not an increment.** `[ПСК]` `sub_630210` (`PoL::PhaseAct::Do`) passes
    /// `*(int*)(this + 12)` — the literal from the script — into slot 3, and slot 3 stores it.
    /// `[ДАН]` 16 calls in the shipped campaign, values 1..5.
    ///
    /// The event (`sub_50F660(&dword_70FD78, spawner, 2, 0)`) is what `ContextCondition` subscribes
    /// to under kind 13 to re-check itself; in the port the condition graph is re-evaluated by
    /// [`crate::logic::pol::runtime::PolRuntime`] on the next fact, so there is no bus to raise it
    /// on yet. C4 owns that re-check.
    ///
    /// ⭐ **Обиды забываются на этом событии.** Рассылка события 2 доходит до слота 1
    /// `EnemyDetectionObserver`, чьё тело уведомления `sub_5752B0` стирает все контейнеры
    /// обид (`sub_575CD0`, ≙ [`RuntimeEnemies::clear`]): «убил члена фракции → фракция
    /// враг» держится до смены фазы/захода, а дальше опять правит статическая таблица.
    pub fn set_phase(&mut self, n: i32) {
        self.phase = n;
        self.enemy_detector.clear();
    }

    /// Slot 4, `GetEpisode()` `0x549F20` — `return dword_70FD6C`. Read by `EpisodeCondition`
    /// (`sub_62F0E0`, `GetEpisode() == const`).
    #[must_use]
    pub const fn episode(&self) -> i32 {
        self.episode
    }

    /// The level the campaign is on — the string `sub_522AE0()` hands out.
    ///
    /// ⛔ **`spawner+100` здесь ВЫЧЕРКНУТО 2026-08-22 (`U9`): это другое поле** — уровень, с
    /// которого пришли (разбор у поля [`Campaign::current_level`]). `[ДИЗ 0x522B02…0x522B2B]`
    /// `sub_522AE0` спавнера вообще не касается: `call 0x403F60` (мир) → слот `+0x20` → слот
    /// `+0x5C`, и строку отдаёт мир, а не спавнер.
    #[must_use]
    pub fn current_level(&self) -> &str {
        &self.current_level
    }

    /// The eight `exit_N` cells of the current level, exactly as `levels.txt` spells them
    /// (`none` included).
    #[must_use]
    pub fn exits(&self) -> &[String; SLOTS] {
        &self.exits
    }

    // -- the forbidden levels ------------------------------------------------

    /// Slot 10, `SetLevelEnabled(name, enabled)` `0x549CF0`, **first half only**.
    ///
    /// `[ПСК+ДИЗ]`:
    ///
    /// ```text
    /// erase every occurrence of `name` from the vector   (sub_548920 = find, then an erase loop)
    /// if (enabled == 0) push_back(name)                  // forbidden == PRESENT in the list
    /// mask = 0; for (i = 0..7) if (exit[i] == name) mask |= 1 << i
    /// cur = *(dword_70FC4C + 16)
    /// sub_534040(dword_70FC4C, enabled ? (cur | mask) : (~mask & cur))
    /// ```
    ///
    /// The last three lines are the SECOND half and are not here — see this module's own doc. The
    /// caller (`logic::pol::act_campaign`) performs them through
    /// [`ScriptWorld::refresh_exit_mask`](crate::logic::pol::world::ScriptWorld::refresh_exit_mask)
    /// in the same act.
    ///
    /// Names are compared byte for byte, because the original's vector holds `std::string` and its
    /// erase pass compares with `operator==`. `[ДАН]` every `enable_level`/`disable_level` argument
    /// in the shipped scripts and every `level` cell of `levels.txt` is lower case, so the shipped
    /// campaign never exercises the difference.
    pub fn set_level_enabled(&mut self, name: &str, on: bool) {
        self.blocked.retain(|blocked| blocked != name);
        if !on {
            self.blocked.push(name.to_owned());
        }
    }

    /// Is this level in the list of forbidden ones? ≙ `sub_548C40(begin, end, name) != 0`, which is
    /// `std::count` — the recon read the loop and its `++i` counter rather than trusting the name.
    #[must_use]
    pub fn is_blocked(&self, name: &str) -> bool {
        self.blocked.iter().any(|blocked| blocked == name)
    }

    /// The forbidden levels, in insertion order — what the save chunk writes after their count.
    #[must_use]
    pub fn blocked(&self) -> &[String] {
        &self.blocked
    }

    /// Slot 9, `QueryExit(mask, out_name)` `0x5498A0` — "is this exit open, and where does it go?"
    ///
    /// `[ПСК]` For the FIRST set bit `i` of `mask`, three tests in order:
    ///
    /// 1. the bit is present in `*(dword_70FC4C + 16)`, the current map's active-zone mask;
    /// 2. `exit[i]` is neither empty nor [`NO_EXIT`];
    /// 3. `sub_548C40(begin, end, exit[i]) == 0` — the destination is NOT forbidden.
    ///
    /// Only then does it answer, and the answer is the DESTINATION level's name.
    ///
    /// ⚠️ **Test 1 is the caller's, not this object's.** That mask lives on the level
    /// (`dword_70FC4C` is the world/joint grid, filled from `.grid`), and this is a global with no
    /// level to look at — the same split as [`Self::set_level_enabled`], and for the same reason
    /// (contract §3). The port's caller already holds it:
    /// [`CrossingPoints`](crate::logic::transitions::CrossingPoints) knows which crossing points a
    /// map physically has, and `GameScene::party_exit` knows which one the party is standing on. So
    /// `mask` here is expected to be already intersected with the map.
    ///
    /// ⚠️ **Which bit is "the first" is not observable in shipped use.** `sub_526E50` asks
    /// `QueryExit(1 << k, 0)` for one k at a time, and `sub_566740` hands over an intersection of
    /// per-cell masks that is a single zone by construction (`mask != 0 && mask != -1`). The port
    /// scans from bit 0 upwards, which is the order a `for (i = 0; i < 8; ++i)` gives.
    #[must_use]
    pub fn query_exit(&self, mask: u32) -> Option<String> {
        let bit = (0..SLOTS).find(|i| mask & (1 << i) != 0)?;
        let destination = &self.exits[bit];
        if destination.is_empty() || destination == NO_EXIT {
            return None;
        }
        if self.is_blocked(destination) {
            return None;
        }
        Some(destination.clone())
    }

    // -- moving between levels -----------------------------------------------

    /// Slots 7 and 8 — `ChangeLevel(to, from)` `0x549EB0` and `ChangeLevel(to)` `0x549ED0`.
    ///
    /// `[ПСК]` slot 8, what `level(X)` calls:
    ///
    /// ```text
    /// unk_70FD8C = sub_522AE0();            // remember the name of the CURRENT level
    /// sub_50F660(&dword_70FD78, spawner, 0, newLevel);   // spawner event #0
    /// sub_523B10(newLevel);                 // the departure itself
    /// ```
    ///
    /// `[ПСК]` slot 7, what `movie(X, level)` calls: `unk_70FD8C = from; sub_523B10(to);` — the same
    /// thing with the entry point named outright instead of taken from where we stand. So `from`
    /// here is `None` for slot 8 and `Some(...)` for slot 7.
    ///
    /// The departure itself is NOT here: `sub_523B10` hands the name to the screen manager
    /// (`sub_46AD10` → `dword_70D3F4` → `sub_479C70`), which is the port's
    /// [`ScriptWorld::request_level`](crate::logic::pol::world::ScriptWorld::request_level) and is
    /// called by the act beside this.
    ///
    /// ⚠️ Spawner event #0 has no port equivalent: who subscribes to it is UNRESOLVED in the recon
    /// (`recon-script-06` §3 item 6), and it is the one difference between the two slots.
    pub fn change_level(&mut self, to: &str, from: Option<&str>) {
        let entry = from.unwrap_or(&self.current_level).to_owned();
        eprintln!("kdr campaign: level change to {to} (arriving from {entry})");
        self.pending_entry = Some(entry);
    }

    /// The level the party is coming from — `unk_70FD8C`, read by the next level's spawner.
    #[must_use]
    pub fn pending_entry(&self) -> Option<&str> {
        self.pending_entry.as_deref()
    }

    /// Part of slot 11, `Spawn(...)` `0x54DD60`: read the level's `levels.txt` row, keep or reset
    /// the phase, and record the new episode.
    ///
    /// `[ПСК]` `recon-script-09` §3.2, the same lines the recon quotes:
    ///
    /// ```text
    /// v54 = sub_54B930(level, &episode, this+4 /*exit[8]*/, entry);
    /// v44[0] = (dword_70FD6C != episode);                   // "the episode changed"
    /// if (v54 && v18 != v19 && dword_70FD6C == episode)
    ///     v23 = dword_70FD68;                               // same episode -> the phase stands
    /// else
    ///     { v23 = 0; dword_70FD68 = 0; }                    // new episode  -> PHASE RESET TO 0
    /// dword_70FD6C = episode;                               // the only writer of the episode
    /// ```
    ///
    /// ⇒ **the phase lives inside an episode**: it survives a level change within one episode and is
    /// zeroed the moment the player lands in another. `[ДАН]` the four episodes of `levels.txt` are
    /// 0 (Lower City), 1 (Gigamarket/Upper), 2 (Sky City), 3 (the station), and the campaign only
    /// ever moves between them through the `*_temp` stub maps and `movie(episodeN, level)`.
    ///
    /// ⚠️ The middle condition `v18 != v19` of that `if` is a pair of iterators the recon reads as
    /// "there are entries" and does not identify further; the port takes "the row was found" to
    /// cover it, because a row that is missing gives neither exits nor entries. Named in the report
    /// as a place the recon does not reach.
    ///
    /// A level with no row at all leaves the exits empty and resets the phase — which is what the
    /// original's `else` branch does when `sub_54B930` answers 0.
    pub fn enter_level(&mut self, name: &str, levels: &LevelTable) {
        let row = levels.get(name);
        let episode = row.map_or(self.episode, |entry| entry.episode);
        if row.is_some() && self.episode == episode {
            // The phase stands.
        } else {
            self.phase = 0;
        }
        self.episode = episode;
        self.current_level = name.to_owned();
        self.exits = std::array::from_fn(|slot| {
            row.and_then(|entry| entry.exits[slot].clone())
                .unwrap_or_else(|| NO_EXIT.to_owned())
        });
        // ⭐ **Обиды забываются на построении уровня.** Слот 11 (`sub_54DD60`) рассылает
        // событие 4 (`[ДИЗ 0x54E25B]`, стоит ДО события 1 `UsualLevelEnter` `0x54E274`),
        // и его тело уведомления `sub_5752B0` стирает все контейнеры обид (`sub_575CD0`,
        // ≙ [`RuntimeEnemies::clear`]): «следующее построение уровня прощает» — обида,
        // нажитая убийством, живёт до выхода с карты. Хвост ЛОАДА СЕЙВА возвращает кусок
        // `logic_enemy_detector` поверх этой стёрки ([`Self::apply_saved_enemy_detector`],
        // зовёт его `GameScene::load_saved_debug_with_progress`) — у оригинала `sub_5744A0`
        // (Load) идёт ПОСЛЕ построения и побеждает его.
        self.enemy_detector.clear();
    }

    // -- faction relations that outlive the level ----------------------------

    /// Record a relation the script set, so the next level load can replay it.
    ///
    /// ≙ nothing of the original by itself — there the faction manager keeps its own state and is
    /// global (`recon-script-06` §Q5). This is the port's way of getting the same lifetime out of a
    /// table it re-parses per level; contract §4. The act that calls it is task C1's.
    pub fn push_alignment(&mut self, a: &str, b: &str, relation: Relation) {
        self.alignment_overrides
            .push((a.to_owned(), b.to_owned(), relation));
    }

    /// Every relation the script has set, in the order it set them — replayed on top of a freshly
    /// parsed `alignment.txt` by the level loader (task C4).
    #[must_use]
    pub fn alignment_overrides(&self) -> &[(String, String, Relation)] {
        &self.alignment_overrides
    }

    /// Рантайм-контейнеры `EnemyDetector` — на чтение (читатели враждебности сцены).
    #[must_use]
    pub fn enemy_detector(&self) -> &crate::logic::alignment::RuntimeEnemies {
        &self.enemy_detector
    }

    /// Рантайм-контейнеры `EnemyDetector` — на запись (обработчик смерти
    /// `sub_575330`-эквивалент в сцене).
    pub fn enemy_detector_mut(&mut self) -> &mut crate::logic::alignment::RuntimeEnemies {
        &mut self.enemy_detector
    }

    // -- сейв (KDR-147 P9 волна 1) -------------------------------------------

    /// Снять кампанию в сериализуемый снимок [`crate::logic::saves::SaveCampaign`] —
    /// кусок `logic_spawner` (слот 1 `sub_54AE70`) + отношения менеджера фракций.
    /// Порядок полей снимка повторяет порядок записи куска.
    #[must_use]
    pub fn saved(&self) -> crate::logic::saves::SaveCampaign {
        crate::logic::saves::SaveCampaign {
            episode: self.episode,
            phase: self.phase,
            current_level: self.current_level.clone(),
            exits: self.exits.clone(),
            blocked: self.blocked.clone(),
            pending_entry: self.pending_entry.clone(),
            alignment_overrides: self
                .alignment_overrides
                .iter()
                .map(
                    |(first, second, relation)| crate::logic::saves::SaveAlignment {
                        first: first.clone(),
                        second: second.clone(),
                        relation: relation.code(),
                    },
                )
                .collect(),
            enemy_detector: crate::logic::saves::SaveEnemyDetector {
                name_to_subteams: self.enemy_detector.name_pairs(),
                subteam_to_names: self.enemy_detector.subteam_pairs(),
            },
        }
    }

    /// Перезаписать кампанию из сейва — вторая половина лоада куска `logic_spawner`.
    /// Тихая запись (как у оригинала: куски перезаписывают поля, ничего не рассылая);
    /// события спавнера и перерасчёт масок выходов — работа вызывающего лоад.
    pub fn apply_saved(&mut self, saved: &crate::logic::saves::SaveCampaign) {
        self.episode = saved.episode;
        self.phase = saved.phase;
        self.current_level = saved.current_level.clone();
        self.exits = saved.exits.clone();
        self.blocked = saved.blocked.clone();
        self.pending_entry = saved.pending_entry.clone();
        self.alignment_overrides = saved
            .alignment_overrides
            .iter()
            .filter_map(|saved| {
                Some((
                    saved.first.clone(),
                    saved.second.clone(),
                    crate::logic::alignment::Relation::from_code(saved.relation)?,
                ))
            })
            .collect();
        self.enemy_detector = crate::logic::alignment::RuntimeEnemies::from_pairs(
            &saved.enemy_detector.name_to_subteams,
            &saved.enemy_detector.subteam_to_names,
        );
    }

    /// Перезаписать ТОЛЬКО рантайм-контейнеры обид из сейва — хвост тракта лоада.
    ///
    /// У оригинала порядок такой: экран загрузки строит уровень ОБЫЧНЫМ входом — событие 4
    /// спавнера стёрло обиды ([`Self::enter_level`]) — и только ПОТОМ куски перезаписывают
    /// состояние: `sub_5744A0` (Load) возвращает `logic_enemy_detector` из файла, и обиды
    /// из сейва переживают загрузку. Порт применяет куски ДО построения (§2.3 проекта
    /// сейвов: свежая расстановка обязана пройти вето восстановленных списков убитых),
    /// поэтому именно ЭТА половина куска возвращается на место после построения. Кампания
    /// целиком здесь не перезаписывается: построение уже пересчитало эпизод/фазу/выходы
    /// из `levels.txt`, и перезапись откатила бы их к моменту сохранения.
    pub fn apply_saved_enemy_detector(&mut self, saved: &crate::logic::saves::SaveEnemyDetector) {
        self.enemy_detector = crate::logic::alignment::RuntimeEnemies::from_pairs(
            &saved.name_to_subteams,
            &saved.subteam_to_names,
        );
    }
}

// ---------------------------------------------------------------------------
// the singleton
// ---------------------------------------------------------------------------

thread_local! {
    /// ≙ `dword_70FD74` plus the three globals beside it. Per THREAD rather than per process for
    /// the same two reasons [`crate::logic::pol::runtime`] gives: the game runs its logic on one
    /// thread, so at run time the two are the same thing, and `cargo test` then gives every test its
    /// own clean campaign with no ordering between tests.
    static CAMPAIGN: RefCell<Option<Campaign>> = const { RefCell::new(None) };
}

/// Start a campaign if there is none. ≙ `sub_549A90`, which creates the spawner on first demand.
///
/// A one-shot: a campaign that already exists is left alone, because creating a second one would
/// throw away the forbidden levels and the phase.
pub fn init() {
    CAMPAIGN.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(Campaign::new());
        }
    });
}

/// Do something with the campaign, starting one first if nobody has.
///
/// # Panics
/// If called re-entrantly (a closure that calls `with` again). Nothing does.
pub fn with<R>(body: impl FnOnce(&mut Campaign) -> R) -> R {
    CAMPAIGN.with(|cell| {
        let mut slot = cell.borrow_mut();
        body(slot.get_or_insert_with(Campaign::new))
    })
}

/// Read the campaign without being able to change it. `None` before anything created one — this
/// one never creates it, so a reader cannot become the thing that decides when the campaign starts.
pub fn peek<R>(body: impl FnOnce(&Campaign) -> R) -> Option<R> {
    CAMPAIGN.with(|cell| cell.borrow().as_ref().map(body))
}

/// Throw the campaign away — a new game, and what a test starts from.
pub fn reset() {
    CAMPAIGN.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "level\tepisode\texit_1\tentry_1\texit_2\tentry_2\texit_3\tentry_3\t\
exit_4\tentry_4\texit_5\tentry_5\texit_6\tentry_6\texit_7\tentry_7\texit_8\tentry_8\t\
Longshot\tleft\ttop\tstep sounds\tLevelName";

    fn row(name: &str, episode: i32, exits: [&str; 3]) -> String {
        format!(
            "{name}\t{episode}\t{}\tnone\t{}\tnone\t{}\tnone\tnone\tnone\tnone\tnone\t\
none\tnone\tnone\tnone\tnone\tnone\tshaders.sys/sky\t4\t7\t\"walk:a=100%\"\tGorod",
            exits[0], exits[1], exits[2]
        )
    }

    fn table(rows: &[String]) -> LevelTable {
        let text = format!("{HEADER}\r\n{}\r\n", rows.join("\r\n"));
        LevelTable::parse(text.as_bytes()).expect("parse")
    }

    fn two_episodes() -> LevelTable {
        table(&[
            row("h_house", 0, ["china_town", "freezone", "none"]),
            row("china_town", 0, ["freezone", "cityhall", "none"]),
            row("prison", 1, ["gigamarket", "science", "none"]),
        ])
    }

    /// The answer the whole module exists for: nothing is forbidden on a new game.
    #[test]
    fn a_new_campaign_forbids_nothing() {
        let campaign = Campaign::new();
        assert!(campaign.blocked().is_empty());
        assert_eq!(campaign.episode(), 0);
        assert_eq!(campaign.phase(), 0);
    }

    #[test]
    fn every_named_exit_is_open_until_a_level_is_forbidden() {
        let mut campaign = Campaign::new();
        campaign.enter_level("h_house", &two_episodes());
        assert_eq!(campaign.query_exit(1), Some("china_town".to_owned()));
        assert_eq!(campaign.query_exit(1 << 1), Some("freezone".to_owned()));
        // Slot 3 says `none`, and slots 4..8 are empty for the same reason.
        assert_eq!(campaign.query_exit(1 << 2), None);
        assert_eq!(campaign.query_exit(1 << 7), None);
        // A mask with no bit at all names no exit; so does one outside the eight slots.
        assert_eq!(campaign.query_exit(0), None);
        assert_eq!(campaign.query_exit(1 << 8), None);
    }

    #[test]
    fn forbidding_the_destination_shuts_the_exit_and_allowing_it_reopens_it() {
        let mut campaign = Campaign::new();
        campaign.enter_level("h_house", &two_episodes());
        campaign.set_level_enabled("china_town", false);
        assert!(campaign.is_blocked("china_town"));
        assert_eq!(campaign.query_exit(1), None);
        assert_eq!(
            campaign.query_exit(1 << 1),
            Some("freezone".to_owned()),
            "закрытие одного уровня не трогает соседний выход"
        );
        campaign.set_level_enabled("china_town", true);
        assert_eq!(campaign.query_exit(1), Some("china_town".to_owned()));
        assert!(campaign.blocked().is_empty());
    }

    /// The erase pass runs on BOTH branches of `sub_549CF0`, so a level forbidden twice is in the
    /// list once and one `enable_level` clears it.
    #[test]
    fn forbidding_the_same_level_twice_files_it_once() {
        let mut campaign = Campaign::new();
        campaign.set_level_enabled("spaceport", false);
        campaign.set_level_enabled("spaceport", false);
        assert_eq!(campaign.blocked(), ["spaceport"]);
        campaign.set_level_enabled("spaceport", true);
        assert!(campaign.blocked().is_empty());
    }

    /// The forbidden list is global: it does not care which level the campaign is on.
    #[test]
    fn the_forbidden_list_survives_a_level_change() {
        let levels = two_episodes();
        let mut campaign = Campaign::new();
        campaign.enter_level("h_house", &levels);
        campaign.set_level_enabled("freezone", false);
        campaign.enter_level("china_town", &levels);
        assert!(campaign.is_blocked("freezone"));
        assert_eq!(campaign.query_exit(1), None, "china_town.exit_1 = freezone");
        assert_eq!(campaign.query_exit(1 << 1), Some("cityhall".to_owned()));
    }

    #[test]
    fn the_phase_survives_a_level_change_inside_one_episode() {
        let levels = two_episodes();
        let mut campaign = Campaign::new();
        campaign.enter_level("h_house", &levels);
        campaign.set_phase(3);
        campaign.enter_level("china_town", &levels);
        assert_eq!(campaign.episode(), 0);
        assert_eq!(campaign.phase(), 3);
    }

    #[test]
    fn the_phase_is_zeroed_by_a_change_of_episode() {
        let levels = two_episodes();
        let mut campaign = Campaign::new();
        campaign.enter_level("h_house", &levels);
        campaign.set_phase(5);
        campaign.enter_level("prison", &levels);
        assert_eq!(campaign.episode(), 1);
        assert_eq!(campaign.phase(), 0);
    }

    /// A level `levels.txt` does not name resets the phase and leaves no exits — the `else` branch
    /// of `sub_54DD60`, where `sub_54B930` answered 0.
    #[test]
    fn a_level_outside_the_table_resets_the_phase_and_has_no_exits() {
        let levels = two_episodes();
        let mut campaign = Campaign::new();
        campaign.enter_level("h_house", &levels);
        campaign.set_phase(4);
        campaign.enter_level("nowhere", &levels);
        assert_eq!(campaign.phase(), 0);
        assert_eq!(campaign.query_exit(1), None);
    }

    /// Slot 8 remembers where we came FROM; slot 7 is told outright.
    #[test]
    fn a_level_change_remembers_where_the_party_came_from() {
        let levels = two_episodes();
        let mut campaign = Campaign::new();
        campaign.enter_level("h_house", &levels);
        campaign.change_level("china_town", None);
        assert_eq!(campaign.pending_entry(), Some("h_house"));
        campaign.change_level("prison", Some("cityhall"));
        assert_eq!(campaign.pending_entry(), Some("cityhall"));
    }

    #[test]
    fn the_singleton_is_one_campaign_per_thread() {
        reset();
        assert_eq!(peek(Campaign::phase), None, "до создания читать нечего");
        init();
        with(|campaign| campaign.set_phase(2));
        init();
        assert_eq!(peek(Campaign::phase), Some(2), "init() второй раз всё стёр");
        reset();
        assert_eq!(peek(Campaign::phase), None);
    }

    /// Рантайм-контейнеры `EnemyDetector` едут через сейв-снимок кампании (кусок
    /// `logic_enemy_detector`) — «отношения от убийств переживают уровень».
    #[test]
    fn the_enemy_detector_containers_ride_the_campaign_snapshot() {
        use crate::logic::alignment::KillSide;
        let mut campaign = Campaign::new();
        campaign.enemy_detector_mut().note_kill(
            &KillSide::Subteam("syndicate".to_owned()),
            &KillSide::Player,
        );
        let saved = campaign.saved();
        let mut restored = Campaign::new();
        restored.apply_saved(&saved);
        assert!(
            restored
                .enemy_detector()
                .is_enemy_name_to_subteam("player", "syndicate"),
            "контейнер пережил снятие/перезапись"
        );
        // Новая кампания — пустые контейнеры (новая игра).
        assert!(Campaign::new().enemy_detector().is_empty());
    }

    /// ⭐ Обиды забываются на спавнер-событиях: построение уровня (слот 11 `sub_54DD60`
    /// → событие 4) и `SetPhase` (слот 3 `sub_54BFD0` → событие 2) доходят до тела
    /// уведомления `sub_5752B0` и стирают контейнеры (`sub_575CD0`). Смысл: «убил члена
    /// фракции → фракция враг ДО КОНЦА ЗАХОДА НА КАРТУ/ФАЗУ».
    #[test]
    fn a_level_build_and_a_phase_change_forget_the_kill_grudges() {
        use crate::logic::alignment::KillSide;
        let mut campaign = Campaign::new();
        campaign.enemy_detector_mut().note_kill(
            &KillSide::Subteam("mercenaries".to_owned()),
            &KillSide::Player,
        );
        assert!(
            campaign
                .enemy_detector()
                .is_enemy_pair("player", "mercenaries"),
            "СТЕНД: обида стоит"
        );

        campaign.enter_level("china_town", &two_episodes());
        assert!(
            !campaign
                .enemy_detector()
                .is_enemy_pair("player", "mercenaries"),
            "построение уровня — событие 4 спавнера: обиды стёрты"
        );

        campaign.enemy_detector_mut().note_kill(
            &KillSide::Subteam("mercenaries".to_owned()),
            &KillSide::Player,
        );
        campaign.set_phase(3);
        assert!(
            !campaign
                .enemy_detector()
                .is_enemy_pair("player", "mercenaries"),
            "SetPhase — событие 2 спавнера: обиды стёрты"
        );
    }

    /// Акт `alignment(...)` — статический писатель `sub_577D30` — рантайм-обиды НЕ
    /// стирает: чистильщик `sub_575CD0` живёт только на спавнер-событиях. «samlee___3
    /// мирит с наёмниками» работает лишь в пределах захода — на построении следующего
    /// уровня стёрка всё равно придёт.
    #[test]
    fn an_alignment_act_does_not_forgive_the_runtime_grudges() {
        use crate::logic::alignment::{KillSide, Relation};
        let mut campaign = Campaign::new();
        campaign.enemy_detector_mut().note_kill(
            &KillSide::Subteam("mercenaries".to_owned()),
            &KillSide::Player,
        );

        campaign.push_alignment("mercenaries", "player", Relation::Neutral);
        assert!(
            campaign
                .enemy_detector()
                .is_enemy_pair("player", "mercenaries"),
            "в пределах уровня нейтрал-акт враждебность от убийств не отменяет"
        );
        // А стёрка на построении всё же приходит.
        campaign.enter_level("china_town", &two_episodes());
        assert!(!campaign
            .enemy_detector()
            .is_enemy_pair("player", "mercenaries"));
    }

    /// Сейв: хвост лоада возвращает кусок `logic_enemy_detector` ПОВЕРХ стёрки
    /// построения — порядок оригинала («сначала строят — событие 4 стирает, потом
    /// `sub_5744A0` перезаписывает»). Обиды из сейва переживают загрузку.
    #[test]
    fn a_save_chunk_returns_the_grudges_after_the_build_erase() {
        use crate::logic::alignment::KillSide;
        let mut campaign = Campaign::new();
        campaign.enemy_detector_mut().note_kill(
            &KillSide::Subteam("syndicate".to_owned()),
            &KillSide::Player,
        );
        let saved = campaign.saved();

        // «Загрузка»: куски применяются до построения, построение стирает…
        let mut restored = Campaign::new();
        restored.apply_saved(&saved);
        restored.enter_level("h_house", &two_episodes());
        assert!(
            restored.enemy_detector().is_empty(),
            "построение уровня стёрло восстановленное — поэтому нужен хвост лоада"
        );
        // …хвост возвращает только кусок обид (кампанию целиком не трогает).
        restored.apply_saved_enemy_detector(&saved.enemy_detector);
        assert!(
            restored
                .enemy_detector()
                .is_enemy_pair("player", "syndicate"),
            "хвост лоада вернул logic_enemy_detector поверх стёрки события 4"
        );
        assert_eq!(
            restored.phase(),
            campaign_phase_after_enter(&two_episodes(), "h_house"),
            "перезапись куска обид фазу построения не откатывает"
        );
    }

    /// Фаза, которую `enter_level` ставит для уровня таблицы (стенд: 0 — строка есть,
    /// эпизод не менялся).
    fn campaign_phase_after_enter(levels: &LevelTable, name: &str) -> i32 {
        let mut campaign = Campaign::new();
        campaign.enter_level(name, levels);
        campaign.phase()
    }
}
