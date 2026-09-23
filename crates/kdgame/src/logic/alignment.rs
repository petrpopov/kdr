//! M7.5: factions -- `Scripts/Logic/alignment.txt` and the "is this one my enemy?" question.
//!
//! # Two files that look alike and are not
//!
//! `alignment.txt` (14 rows: `subteam`, `enemies`, `friends`, `name`, `description`) is the COMBAT
//! graph. Its `subteam` keys are the same ones `Scripts/Spawn/ai.txt` puts in its own `subteam`
//! column, which is how a spawned body joins a faction ([`super::ai_table`]).
//!
//! `forces.txt` (13 rows: `sys_name`, `name`, `type`, `description`) is NOT this table under
//! another name -- it is the in-game journal's own faction handbook (`JournalDetail::ForceInfo`,
//! read by `sub_518FB0`). Measured: only `syndicate`, `army`, `trade_coalition`, `player` and
//! `new_order` spell the same in both; `police`/`htpd`, `s_service`/`securityservice`,
//! `crusader`/`crusaders`, `mercenaries`/`freehunters` are different strings. Nothing here reads
//! it.
//!
//! # What the engine builds, and what it asks
//!
//! `sub_576C80` (RTTI type `EnemyDetector`) reads `alignment.<subteam>.name/.enemies/.friends`,
//! splits the two list columns on spaces, treats the literal `none` as an empty list, and keeps
//! enemies and friends in two separate containers.
//!
//! `sub_5767A0` is the question: it resolves both entities to their subteam nodes and answers true
//! only when the second appears in the FIRST's own enemies list. So **a differing `human_type`
//! (`player`/`enemy`/`civilian`) is necessary but not sufficient** -- hostility is decided by this
//! graph, not by the side code.
//!
//! ⚠️ The `friends` column is parsed by the original and then read by nothing recon could find. It
//! is carried here for the same reason: so the data is not silently dropped.
//!
//! # The relation codes
//!
//! `GameLogicDetail::PrintForceRelationChange` (`sub_510CB0`) names them, and it used to be the
//! only place in the binary that did: `0` neutral, `1` enemy, `2` friend.
//!
//! Task C1 settled it a second, independent way. `[ДИЗ]` `0x631AB0` is `PoL::AlignmentAct`'s
//! constructor -- it stores `&PoL::AlignmentAct::vftable` and then turns the script's third
//! argument into the very field the act's body passes to the writer:
//!
//! ```text
//! "friends" | "friend" | "friendly"      -> *(this+12) = 2
//! "enemy"   | "enemies" | "hostile"      -> *(this+12) = 1
//! "neutral" | "neutrals" | "neutrally"   -> *(this+12) = 0
//! (anything else)                        -> *(this+12) is never written
//! ```
//!
//! ⚠️ `docs/audit/recon-script-06-campaign.md` §Вопрос 6 and §5 п.4 state the opposite
//! (`1 = friends`, `2 = enemy`). That report read the writer `sub_577D30` from pseudocode and
//! labelled its two containers backwards. `[ДИЗ]` settles it: `0x577E15` dispatches `rel == 1` to
//! `sub_577B90`, which writes the container at `this+0x28`, and `0x577E18` sends `rel == 2` to
//! `sub_577C60`, which writes `this+0x34`. The container at `this+0x28` is the ENEMIES one --
//! it is what the hostility questions read (`[ДИЗ]` `sub_5767A0` at `0x5767E4` and
//! `sub_576A80` at `0x576AF7`, both `this + 10` dwords = byte `0x28`). So `1` really is enemy.
//!
//! What changes a relation at runtime is no longer unresolved either: the act `alignment(a,b,rel)`
//! does, through [`Alignment::set_relation`]. And killing does, through [`RuntimeEnemies`] --
//! the second writer, read below.

use std::collections::{BTreeMap, BTreeSet};

use super::table::{Table, TableError};

/// The one faction the engine looks up BY NAME: `sub_576A80` builds its whole answer out of
/// `enemies[ id["player"] ]`, and the literal `"player"` is pushed right there in the function
/// body ([ДИЗ] `0x576A80`, string in `EnemyDetector::sub_575330` too).
///
/// ⭐ It is the FIRST row of the shipped `alignment.txt`, and that is why the id counter matters:
/// [ДИЗ] `0x576360` is `mov dword ptr [ecx+0x40], 1` before the loader runs, so ids start at ONE.
/// Had they started at zero, `player` would have got `0` and `sub_576A80`'s own `pid == 0` guard
/// would have switched combat mode off for the whole game.
pub const PLAYER_FACTION: &str = "player";

/// The relation codes the original names in its own log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Neutral,
    Enemy,
    Friend,
}

impl Relation {
    /// The code the original prints this relation under: neutral `0`, enemy `1`, friend `2`.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            Relation::Neutral => 0,
            Relation::Enemy => 1,
            Relation::Friend => 2,
        }
    }

    /// The inverse of [`Self::code`]; `None` for a code the original does not name.
    #[must_use]
    pub const fn from_code(code: i32) -> Option<Relation> {
        match code {
            0 => Some(Relation::Neutral),
            1 => Some(Relation::Enemy),
            2 => Some(Relation::Friend),
            _ => None,
        }
    }
}

/// One row: a subteam and the two lists it declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Faction {
    pub subteam: String,
    /// Split on spaces; the literal `none` yields an EMPTY list, not a one-element one.
    pub enemies: Vec<String>,
    /// Parsed because the original parses it. Nothing reads it -- see the module doc.
    pub friends: Vec<String>,
    /// The localized display name, verbatim.
    pub name: String,
}

/// The whole graph.
#[derive(Debug, Clone, Default)]
pub struct Alignment {
    factions: Vec<Faction>,
    by_subteam: BTreeMap<String, usize>,
}

impl Alignment {
    /// Parse `alignment.txt` out of raw file bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, TableError> {
        let table = Table::parse("alignment.txt", bytes)?;
        let mut factions = Vec::new();
        let mut by_subteam = BTreeMap::new();
        for row in table.rows() {
            let subteam = row.required("subteam")?.to_owned();
            let enemies = split_list(row.required("enemies")?);
            let friends = split_list(row.required("friends")?);
            let name = row.required("name")?.to_owned();
            let index = factions.len();
            // First row wins, the way `super::ai_table` resolves its own duplicate keys. The
            // original builds a `std::map` node per row, and a `std::map` insert keeps whichever
            // key arrived first -- but no shipped row repeats a subteam, so nothing in the game
            // exercises either reading.
            by_subteam.entry(subteam.clone()).or_insert(index);
            factions.push(Faction {
                subteam,
                enemies,
                friends,
                name,
            });
        }
        Ok(Alignment {
            factions,
            by_subteam,
        })
    }

    /// The row for a subteam name, or `None` when the file has no such faction.
    #[must_use]
    pub fn get(&self, subteam: &str) -> Option<&Faction> {
        self.by_subteam.get(subteam).map(|&i| &self.factions[i])
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.factions.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.factions.is_empty()
    }

    /// Does `subject` list `other` among its own enemies? `false` when `subject` is not a known
    /// faction at all -- an unknown name declares no enemies.
    #[must_use]
    pub fn is_enemy(&self, subject: &str, other: &str) -> bool {
        self.get(subject)
            .is_some_and(|f| f.enemies.iter().any(|e| e == other))
    }

    /// The same lookup expressed as a [`Relation`]: [`Relation::Enemy`] when `subject` lists
    /// `other` as an enemy, [`Relation::Friend`] when it lists it as a friend, and
    /// [`Relation::Neutral`] otherwise. The FRIEND arm is this port's own reading -- the
    /// original's own `is enemy` query never consults the friends list.
    #[must_use]
    pub fn relation(&self, subject: &str, other: &str) -> Relation {
        let Some(faction) = self.get(subject) else {
            return Relation::Neutral;
        };
        if faction.enemies.iter().any(|e| e == other) {
            return Relation::Enemy;
        }
        if faction.friends.iter().any(|f| f == other) {
            return Relation::Friend;
        }
        Relation::Neutral
    }

    /// Set the relation between two factions, in BOTH directions. ≙ `PoL::AlignmentAct`'s body
    /// `sub_631CD0`, which fetches the faction manager and calls the writer `sub_577D30` twice --
    /// once as `(A, B, rel)` and once as `(B, A, rel)`. That is why the shipped campaign writes
    /// `alignment(police,player,neutral)` and `alignment(player,syndicate,neutral)` with no visible
    /// difference: the order of the two names does not matter.
    ///
    /// A name that is not a faction of this table is a silent no-op, the same answer
    /// [`Self::is_enemy`] gives it. That is the original's own answer too: `[ДИЗ]` `0x577D5B
    /// test esi, esi` / `0x577D5D je` and `0x577D63 test eax, eax` / `0x577D65 je` leave
    /// `sub_577D30` immediately when either id came back `0`, and ids start at `1`
    /// ([`PLAYER_FACTION`]). ⚠️ In the shipped campaign this fires often: `alignment(...)` names
    /// 25 different subteams across the `.act` files and only 14 of them have a row in
    /// `alignment.txt` -- `crazy_bot`, `htpd`, `freehunters`, `hostage` and ten more do nothing at
    /// all, in the original as here.
    pub fn set_relation(&mut self, a: &str, b: &str, relation: Relation) {
        self.set_one_way(a, b, relation);
        self.set_one_way(b, a, relation);
    }

    /// One half of [`Self::set_relation`] — one call of `sub_577D30`.
    ///
    /// `[ДИЗ]` `0x577DFD cmp esi, [ebp+0x10]` / `0x577E00 je`: nothing happens at all when the
    /// relation already holds. Otherwise `0x577E0C call 0x575D70` drops the pair from BOTH of the
    /// subject's containers first (that call is what spells `neutral`, which has no container of
    /// its own), and only then `0x577E29`/`0x577E1E` add it back to the enemies or the friends
    /// list.
    fn set_one_way(&mut self, subject: &str, other: &str, relation: Relation) {
        let (Some(&index), Some(_)) = (self.by_subteam.get(subject), self.by_subteam.get(other))
        else {
            return;
        };
        if self.writer_relation(subject, other) == relation {
            return;
        }
        let faction = &mut self.factions[index];
        faction.enemies.retain(|name| name != other);
        faction.friends.retain(|name| name != other);
        match relation {
            Relation::Enemy => faction.enemies.push(other.to_owned()),
            Relation::Friend => faction.friends.push(other.to_owned()),
            Relation::Neutral => {}
        }
    }

    /// What the WRITER considers the current relation — deliberately not [`Self::relation`].
    ///
    /// `[ДИЗ]` `sub_577D30` builds it in two steps, and the second overwrites the first:
    /// `0x577DAB mov edx, 1` / `0x577DB0 cmovne esi, edx` off the enemies container, then
    /// `0x577DF5 mov edx, 2` / `0x577DFA cmovne esi, edx` off the friends one. So a pair that
    /// somehow sits in both lists reads back as FRIEND here, while [`Self::relation`] — which
    /// models the hostility question `sub_5767A0`, a function that never looks at friends — reads
    /// it back as ENEMY. The two disagree only on data no shipped row produces; they are kept
    /// apart because they are two different functions of the original.
    ///
    /// ⭐ Public since the relation-line listener (`GameLogicDetail::PrintForceRelationChange`,
    /// `sub_510CB0`) joined the port: the scene must ask the SAME reader the writer gates on
    /// ([ДИЗ 0x577DFD `cmp esi, [ebp+0x10]` / je]) to know whether a direction actually changed —
    /// `crate::level::scene::GameScene::set_alignment` diffs it across
    /// [`Self::set_relation`](Self::set_relation).
    pub fn writer_relation(&self, subject: &str, other: &str) -> Relation {
        let Some(faction) = self.get(subject) else {
            return Relation::Neutral;
        };
        let mut current = Relation::Neutral;
        if faction.enemies.iter().any(|name| name == other) {
            current = Relation::Enemy;
        }
        if faction.friends.iter().any(|name| name == other) {
            current = Relation::Friend;
        }
        current
    }
}

/// Split one `enemies`/`friends` cell. The literal `none` is the empty list; extra spaces produce
/// no empty entries.
#[must_use]
pub fn split_list(cell: &str) -> Vec<String> {
    if cell == "none" {
        return Vec::new();
    }
    cell.split_whitespace().map(|s| s.to_owned()).collect()
}

// ---------------------------------------------------------------------------
// ⭐ Движковый писатель «убил члена фракции → вся фракция враг» (`sub_575330`)
// ---------------------------------------------------------------------------

/// ⭐ **Кто убил и кого убили** — резолв типа сущности и имени, как его делает слот 1
/// `EnemyDetector` `sub_575330` (синглтон `dword_710E5C`, подписан кодом `3` шины менеджера
/// ctor'ом `sub_573B50`). Тип — байт стороны `sub_516670` (`*(e+8)`), имя — ИМЯ ФРАКЦИИ:
/// тип `4` — литерал [`PLAYER_FACTION`], типы `2`/`8` — слот 3 контекста подкоманды
/// (`sub_4FB390` = `*(e+0x14)`, имя из `label → ai.txt → subteam`): Лор и рядовой боевик
/// несут одно и то же «syndicate», Тору-торговец — «trade_coalition». Контекста нет
/// (`civ → none`) — сущность в вопросах враждебности не участвует вовсе.
///
/// В порту резолв делает [`crate::level::scene::GameScene::engine_kill_side`]: сторона —
/// из СЛОВА записи (тот же второй хозяин, что у [`crate::logic::registry`]), имя —
/// колонка `subteam` расстановки (`s_a` → `syndicate`). Имя героя (`lor`, `samlee`) в
/// резолве НЕ участвует — таких строк в `alignment.txt` нет (кроме специальной
/// «фракции-одиночки» `samlee`), см. доку `docs/audit/recon-faction-relations-model.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillSide {
    /// Сторона игрока (байт `4`).
    Player,
    /// Именованный герой — его собственное имя, а не подкоманда.
    Named(String),
    /// Рядовой NPC — имя его подкоманды.
    Subteam(String),
}

/// Что решил [`RuntimeEnemies::note_kill`] — какой случай контракта сработал. Сцене нужен
/// исход, потому что УВЕДОМЛЕНИЯ (строка ленты, `0x23`, событие `9`) у неё свои.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillOutcome {
    /// **СЛУЧАЙ B1**: оба именованные (герой/герой, герой/игрок) — враждебность ПАРЫ в обе
    /// стороны. Пишется тем же писателем, каким пишет скриптовый акт
    /// ([`Alignment::set_relation`] ≙ `sub_577D30` ×2): те же контейнеры, тот же слушатель
    /// строк (`PrintForceRelationChange`, `sub_510CB0`), тот же хвост (`0x23` + событие `9`).
    /// Имя вне `alignment.txt` писатель молча отказывает — ровно как `id == 0` у оригинала.
    NamedPair {
        /// Имя жертвы.
        victim: String,
        /// Имя убийцы (`"player"` для стороны игрока).
        killer: String,
    },
    /// **СЛУЧАЙ B2 (главный)**: игрок убил рядового подкоманды `subteam` — рантайм-пара
    /// `"player"` → `subteam` в контейнерах [`RuntimeEnemies`]; вся подкоманда — враг.
    PlayerVsSubteam {
        /// Подкоманда жертвы.
        subteam: String,
    },
    /// **СЛУЧАЙ B3**: именованного убил рядовой подкоманды `subteam` — пара
    /// `victim_name` → `subteam`.
    SubteamVsNamed {
        /// Имя жертвы.
        name: String,
        /// Подкоманда убийцы.
        subteam: String,
    },
}

/// ⭐ **Рантайм-контейнеры `EnemyDetector`, которые растут от УБИЙСТВ** (`sub_575330`), —
/// вторые руки менеджера фракций рядом со статической таблицей [`Alignment`].
///
/// Ключевой факт владельца, подтверждённый байтами (диз `sub_575330`, 2026-09): смерть члена
/// фракции от руки игрока объявляет врагом ВСЮ его фракцию — без единого `alignment()`
/// в скриптах. У оригинала это ДВЕ пары контейнеров менеджера, и запрос `sub_5767A0`
/// выбирает между ними по типам сторон: имя↔имя → `+40`, имя↔подкоманда → `+68`,
/// подкоманда↔имя → `+80`, подкоманда↔подкоманда → `+92`. Здесь живут ДВА, которых
/// достаточно обоим читателям порта (`sub_576130` «враг ли увиденный player-стороне» и
/// парный запрос `sub_5767A0` — читатели сцены ниже); пары имя↔имя отдельным контейнером
/// НЕ заведено: случай B1 у порта пишется статическим писателем ([`Alignment::set_relation`],
/// ≙ тот же `sub_577D30` оригинала), подкоманда↔подкоманда контрактю `sub_575330` не
/// производится вовсе.
///
/// **Откуда состояние и куда уходит.** У оригинала это поле глобального синглтона
/// `dword_710E5C` — живёт поверх уровней и пишется в сейв секцией `logic_enemy_detector`
/// (`sub_5744A0`; `sub_50EC10`, кусок 235). Здесь то же время жизни даёт поле
/// [`crate::logic::campaign::Campaign::enemy_detector`]: кампания переживает уровень, её
/// [`crate::logic::campaign::Campaign::saved`] — кусок сейва.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeEnemies {
    /// `this+68`: имя → подкоманды, объявленные врагами этому имени (`"player"` → `syndicate`).
    name_to_subteams: BTreeMap<String, BTreeSet<String>>,
    /// `this+80`: подкоманда → имена, объявленные врагами этой подкоманде — обратное
    /// направление того же факта (подкоманда должна уметь СПРОСИТЬ про игрока: цели ИИ
    /// `sub_573620` идут через парный запрос в обе стороны). Пишется всегда ВМЕСТЕ с
    /// `name_to_subteams`, одним вызовом `note_kill`.
    subteam_to_names: BTreeMap<String, BTreeSet<String>>,
}

/// Insert one pair; answers whether the value is NEW for the key — the "actually changed" gate
/// ([ДИЗ `0x577DFD`] оригинала: no-op не уведомляет никого).
fn insert_pair(map: &mut BTreeMap<String, BTreeSet<String>>, key: &str, value: &str) -> bool {
    map.entry(key.to_owned())
        .or_default()
        .insert(value.to_owned())
}

impl RuntimeEnemies {
    /// ≙ **`sub_575330`, случай B1/B2/B3.** Записывает рантайм-контейнеры и отвечает, ЧТО
    /// случилось — `None` значит «движок молчит»: жертва — игрок (первая же проверка
    /// обработчика), пара без игрока и без героя, или повтор уже стоящей пары (гейт
    /// «фактической смены»: повторное убийство бойца уже враждебной фракции не пишет ни
    /// строки, ни события).
    ///
    /// Случай B1 контейнеры НЕ трогает — его запись уходит статическому писателю, сцене
    /// остаётся только вызвать [`Alignment::set_relation`]-путь; исход возвращён для неё.
    pub fn note_kill(&mut self, victim: &KillSide, killer: &KillSide) -> Option<KillOutcome> {
        // Жертва player → выход (контракт `sub_575330`).
        if *victim == KillSide::Player {
            return None;
        }
        match (victim, killer) {
            // B2 (главный): игрок убил рядового подкоманды S — "player"→S в обе стороны.
            (KillSide::Subteam(subteam), KillSide::Player) => {
                let fresh = insert_pair(&mut self.name_to_subteams, PLAYER_FACTION, subteam);
                insert_pair(&mut self.subteam_to_names, subteam, PLAYER_FACTION);
                fresh.then(|| KillOutcome::PlayerVsSubteam {
                    subteam: subteam.clone(),
                })
            }
            // B3: именованного убил рядовой подкоманды S — имя жертвы→S.
            (KillSide::Named(name), KillSide::Subteam(subteam)) => {
                let fresh = insert_pair(&mut self.name_to_subteams, name, subteam);
                insert_pair(&mut self.subteam_to_names, subteam, name);
                fresh.then(|| KillOutcome::SubteamVsNamed {
                    name: name.clone(),
                    subteam: subteam.clone(),
                })
            }
            // B1: оба именованные (герой/игрок, герой/герой) — исход уходит писателю пар.
            (KillSide::Named(victim), KillSide::Player) => Some(KillOutcome::NamedPair {
                victim: victim.clone(),
                killer: PLAYER_FACTION.to_owned(),
            }),
            (KillSide::Named(victim), KillSide::Named(killer)) => Some(KillOutcome::NamedPair {
                victim: victim.clone(),
                killer: killer.clone(),
            }),
            // Прочие сочетания контрактом `sub_575330` не производятся: жертва-рядовой от
            // руки чужого рядового никого ни к кому не записывает.
            _ => None,
        }
    }

    /// ≙ читатель `sub_576130` для рядового (тип `8`): «враг ли увиденный player-стороне» —
    /// подкоманда увиденного сидит в контейнере `+68` имени. Пустая подкоманда — не враг
    /// никогда (как и у статической таблицы).
    #[must_use]
    pub fn is_enemy_name_to_subteam(&self, name: &str, subteam: &str) -> bool {
        !subteam.is_empty()
            && self
                .name_to_subteams
                .get(name)
                .is_some_and(|set| set.contains(subteam))
    }

    /// Обратное направление того же вопроса (`+80`): подкоманда спрашивает про имя — то,
    /// чем цели ИИ `sub_573620` сводят подкоманду с игроком/героем.
    #[must_use]
    pub fn is_enemy_subteam_to_name(&self, subteam: &str, name: &str) -> bool {
        !name.is_empty()
            && self
                .subteam_to_names
                .get(subteam)
                .is_some_and(|set| set.contains(name))
    }

    /// Парный запрос без знания, КТО из двух имя, а кто подкоманда: контейнеры сами
    /// подсказывают устройство пары. Направление одностороннее (`a` спрашивает про `b`),
    /// как у [`Alignment::is_enemy`].
    #[must_use]
    pub fn is_enemy_pair(&self, a: &str, b: &str) -> bool {
        self.is_enemy_name_to_subteam(a, b) || self.is_enemy_subteam_to_name(a, b)
    }

    /// Пары `+68` (имя, подкоманда) в порядке ключей — раскладка для куска сейва
    /// `logic_enemy_detector`.
    #[must_use]
    pub fn name_pairs(&self) -> Vec<(String, String)> {
        flatten_pairs(&self.name_to_subteams)
    }

    /// Пары `+80` (подкоманда, имя) — вторая раскладка того же куска.
    #[must_use]
    pub fn subteam_pairs(&self) -> Vec<(String, String)> {
        flatten_pairs(&self.subteam_to_names)
    }

    /// Восстановить контейнеры из раскладок сейва (тихая запись, как у всех кусков лоада).
    #[must_use]
    pub fn from_pairs(name_pairs: &[(String, String)], subteam_pairs: &[(String, String)]) -> Self {
        let mut runtime = Self::default();
        for (name, subteam) in name_pairs {
            insert_pair(&mut runtime.name_to_subteams, name, subteam);
        }
        for (subteam, name) in subteam_pairs {
            insert_pair(&mut runtime.subteam_to_names, subteam, name);
        }
        runtime
    }

    /// ≙ **чистильщик `sub_575CD0`** — стереть все обиды разом. У оригинала это тело
    /// уведомления `sub_5752B0` слота 1 (vtable `EnemyDetectionObserver` `0x6942AC`),
    /// подписанного ctor'ом `sub_573B50` (`sub_549830`) на СУБЪЕКТ СПАВНЕРА
    /// (`dword_70FD78`/`70FD7C`): любое спавнер-событие — построение уровня
    /// (`sub_54DD60`, событие 4), `SetPhase` (`sub_54BFD0`, событие 2), `sub_54BF60`
    /// (событие 3), смена уровня (`sub_549ED0`, событие 0), скриптовый спавн-акт
    /// (`sub_54B1B0`, произвольный код; зовут `sub_4794E0`/`sub_5287F0`/`sub_630350`) —
    /// доходит до этого тела и обнуляет контейнеры. Смысл: «убил члена фракции → фракция
    /// враг ДО КОНЦА ЗАХОДА НА КАРТУ/ФАЗУ»; именованная таблица (`alignment.txt` + акты)
    /// живёт всегда и прощения не требует.
    ///
    /// Контейнер `+92` (подкоманда↔подкоманда) у порта не заведён — стирать нечего (см.
    /// доку структуры). Вызовы живут в точках спавнер-событий порта:
    /// [`crate::logic::campaign::Campaign::enter_level`] (построение),
    /// [`crate::logic::campaign::Campaign::set_phase`] (фаза) и акт `spawnz`
    /// (`logic::pol::act_entity`); события 3 и 0 у порта шва не имеют (смена уровня
    /// подменяется следующим построением, где стирается то же самое). Хвост ЛОАДА СЕЙВА
    /// возвращает кусок `logic_enemy_detector` поверх этой стёрки —
    /// [`crate::logic::campaign::Campaign::apply_saved_enemy_detector`]: у оригинала
    /// `sub_5744A0` (Load) идёт ПОСЛЕ построения и побеждает его.
    pub fn clear(&mut self) {
        self.name_to_subteams.clear();
        self.subteam_to_names.clear();
    }

    /// Пусты ли оба контейнера — тестовый шов и гейт сейв-раскладок.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.name_to_subteams.is_empty() && self.subteam_to_names.is_empty()
    }
}

/// Раскладка одной карты в отсортированный список пар — порядок записи куска сейва.
fn flatten_pairs(map: &BTreeMap<String, BTreeSet<String>>) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for (key, values) in map {
        for value in values {
            pairs.push((key.clone(), value.clone()));
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_list_normal_case() {
        let v = split_list("a b c");
        assert_eq!(v, vec!["a", "b", "c"]);
    }

    #[test]
    fn split_list_none_is_empty() {
        let v = split_list("none");
        assert!(v.is_empty());
        assert_ne!(v, vec!["none".to_owned()]);
    }

    #[test]
    fn split_list_double_space() {
        let v = split_list("a  b");
        assert_eq!(v, vec!["a", "b"]);
    }

    #[test]
    fn split_list_empty() {
        let v = split_list("");
        assert!(v.is_empty());
    }

    fn sample_table() -> Alignment {
        let bytes = b"subteam\tenemies\tfriends\tname\tdescription\r\nplayer\tpolice mercenaries army s_service crusader\tnone\t\xc8\xb3\xf2\xee\xea\t...\r\npolice\tplayer syndicate\tarmy s_service mercenaries trade_coalition pub_security rich_guard bar_guard\t\xcf\xee\xeb\xee\xf6\xe8\xff\t...\r\nsyndicate\tpolice trade_coalition\tbar_guard\t\xd1\xe8\xed\xe4\xe8\xea\xe0\xf2\t...\r\nbar_guard\tpub_security\tsyndicate police\t\xce\xf5\xf0\xe0\xed\xe0 \xe1\xe0\xf0\xe0\t...\r\n";
        Alignment::parse(bytes).expect("parse")
    }

    #[test]
    fn parses_four_rows() {
        let a = sample_table();
        assert_eq!(a.len(), 4);
    }

    #[test]
    fn player_enemies_are_exact() {
        let a = sample_table();
        assert_eq!(
            a.get("player").unwrap().enemies,
            vec!["police", "mercenaries", "army", "s_service", "crusader"]
        );
    }

    #[test]
    fn player_friends_are_empty() {
        let a = sample_table();
        assert!(a.get("player").unwrap().friends.is_empty());
    }

    #[test]
    fn syndicate_friends_are_bar_guard() {
        let a = sample_table();
        assert_eq!(a.get("syndicate").unwrap().friends, vec!["bar_guard"]);
    }

    /// The lookup is ONE-WAY: it reads the SUBJECT's own enemies list and nothing else.
    ///
    /// The shipped data carries a genuinely asymmetric pair, and it is the whole point of this
    /// test: `syndicate` names `trade_coalition` as an enemy, and `trade_coalition` has no row
    /// here at all. A symmetric implementation -- `enemies(a).contains(b) || enemies(b).contains(a)`
    /// -- passes every mutual pair below and fails only on this one.
    #[test]
    fn is_enemy_reads_only_the_subjects_own_list() {
        let a = sample_table();
        assert!(
            a.is_enemy("syndicate", "trade_coalition"),
            "syndicate names trade_coalition"
        );
        assert!(
            !a.is_enemy("trade_coalition", "syndicate"),
            "and trade_coalition does not name syndicate back"
        );
        assert_ne!(
            a.is_enemy("syndicate", "trade_coalition"),
            a.is_enemy("trade_coalition", "syndicate"),
            "the relation must NOT be symmetrised"
        );
        // Mutual pairs still hold, in both directions.
        assert!(a.is_enemy("player", "police"));
        assert!(a.is_enemy("police", "player"));
        // And a friendship is not an enmity in either direction.
        assert!(!a.is_enemy("syndicate", "bar_guard"));
        assert!(!a.is_enemy("bar_guard", "syndicate"));
        assert_eq!(a.relation("bar_guard", "syndicate"), Relation::Friend);
    }

    #[test]
    fn unknown_faction() {
        let a = sample_table();
        assert!(!a.is_enemy("net takoy", "police"));
        assert!(a.get("net takoy").is_none());
        assert_eq!(a.relation("net takoy", "police"), Relation::Neutral);
    }

    #[test]
    fn relation_covers_three_outcomes() {
        let a = sample_table();
        assert_eq!(a.relation("player", "police"), Relation::Enemy);
        assert_eq!(a.relation("bar_guard", "police"), Relation::Friend);
        assert_eq!(a.relation("player", "samlee"), Relation::Neutral);
    }

    #[test]
    fn relation_codes_round_trip() {
        for r in [Relation::Neutral, Relation::Enemy, Relation::Friend] {
            assert_eq!(Relation::from_code(r.code()), Some(r));
        }
        assert_eq!(Relation::from_code(3), None);
        assert_eq!(Relation::from_code(-1), None);
    }

    /// `alignment(a,b,enemy)` writes BOTH rows — the act calls `sub_577D30` twice.
    #[test]
    fn set_relation_writes_both_directions() {
        let mut a = sample_table();
        assert_eq!(a.relation("syndicate", "player"), Relation::Neutral);
        assert_eq!(a.relation("player", "syndicate"), Relation::Neutral);

        a.set_relation("player", "syndicate", Relation::Enemy);

        assert_eq!(a.relation("player", "syndicate"), Relation::Enemy);
        assert_eq!(
            a.relation("syndicate", "player"),
            Relation::Enemy,
            "the writer is called for (B,A) as well, so the back row must move too"
        );
        assert!(a.is_enemy("syndicate", "player"));
    }

    /// `neutral` has no container of its own: it is the removal from both lists that `sub_575D70`
    /// performs, and it has to undo a friendship as readily as an enmity.
    #[test]
    fn neutral_clears_whichever_list_held_the_pair() {
        let mut a = sample_table();
        assert_eq!(a.relation("player", "police"), Relation::Enemy);
        a.set_relation("player", "police", Relation::Neutral);
        assert_eq!(a.relation("player", "police"), Relation::Neutral);
        assert_eq!(a.relation("police", "player"), Relation::Neutral);
        assert!(!a.is_enemy("player", "police"));

        assert_eq!(a.relation("bar_guard", "syndicate"), Relation::Friend);
        a.set_relation("bar_guard", "syndicate", Relation::Neutral);
        assert_eq!(a.relation("bar_guard", "syndicate"), Relation::Neutral);
        assert_eq!(a.relation("syndicate", "bar_guard"), Relation::Neutral);
    }

    /// Switching sides moves the pair from one list to the other rather than leaving it in both.
    #[test]
    fn an_enemy_can_become_a_friend() {
        let mut a = sample_table();
        a.set_relation("player", "police", Relation::Friend);
        assert_eq!(a.relation("player", "police"), Relation::Friend);
        assert!(
            !a.get("player")
                .unwrap()
                .enemies
                .iter()
                .any(|e| e == "police"),
            "`sub_575D70` drops the pair from the enemies container before the friends one grows"
        );
        assert!(!a.is_enemy("player", "police"));
        assert!(!a.is_enemy("police", "player"));
    }

    /// Writing the relation that already holds changes nothing — and, in particular, does not
    /// duplicate the name in the list.
    #[test]
    fn setting_the_relation_that_already_holds_is_a_no_op() {
        let mut a = sample_table();
        let before = a.get("player").unwrap().enemies.clone();
        a.set_relation("player", "police", Relation::Enemy);
        assert_eq!(a.get("player").unwrap().enemies, before);
    }

    /// A subteam this table never declared is a silent refusal, in BOTH argument positions.
    /// The shipped campaign leans on it: `alignment(player,htpd,enemy)` names a subteam
    /// `alignment.txt` has no row for.
    #[test]
    fn an_unknown_faction_is_refused_silently() {
        let mut a = sample_table();
        a.set_relation("player", "htpd", Relation::Enemy);
        assert!(a.get("htpd").is_none());
        assert_eq!(a.relation("player", "htpd"), Relation::Neutral);
        assert_eq!(
            a.get("player").unwrap().enemies,
            vec!["police", "mercenaries", "army", "s_service", "crusader"],
            "an unresolvable name must not grow the list either"
        );

        a.set_relation("htpd", "player", Relation::Enemy);
        assert_eq!(a.relation("player", "htpd"), Relation::Neutral);
    }

    #[test]
    fn enemies_beat_friends() {
        let raw = b"subteam\tenemies\tfriends\tname\tdescription\r\nx\ty\ty\tX\t...\r\n";
        let a = Alignment::parse(raw).expect("parse");
        assert_eq!(a.relation("x", "y"), Relation::Enemy);
        assert_ne!(a.relation("x", "y"), Relation::Friend);
    }

    // ---- ⭐ RuntimeEnemies: движковый писатель sub_575330 -------------------------------

    use KillSide::{Named, Player, Subteam};

    /// **СЛУЧАЙ B2 (главный)**: игрок убил рядового подкоманды S — рантайм-пара
    /// «player»→S в ОБОИХ контейнерах, и читатель `sub_576130` отвечает «враг».
    #[test]
    fn a_player_kill_of_a_subteam_member_turns_the_subteam_hostile() {
        let mut runtime = RuntimeEnemies::default();
        // Статика молчит (syndicate НЕ в enemies строки player) — вся враждебность из контейнера.
        let outcome = runtime.note_kill(&Subteam("syndicate".to_owned()), &Player);
        assert_eq!(
            outcome,
            Some(KillOutcome::PlayerVsSubteam {
                subteam: "syndicate".to_owned()
            })
        );
        assert!(
            runtime.is_enemy_name_to_subteam("player", "syndicate"),
            "sub_576130: увиденный рядовой syndicate — враг player-стороне"
        );
        assert!(
            runtime.is_enemy_subteam_to_name("syndicate", "player"),
            "обратное направление (+80): подкоманда спрашивает про игрока"
        );
        assert!(runtime.is_enemy_pair("player", "syndicate"));
        assert!(runtime.is_enemy_pair("syndicate", "player"));
        // Соседние подкоманды и пустые имена не при делах.
        assert!(!runtime.is_enemy_name_to_subteam("player", "police"));
        assert!(!runtime.is_enemy_name_to_subteam("player", ""));
        assert!(!runtime.is_enemy_pair("police", "player"));
    }

    /// Гейт «фактической смены» ([ДИЗ 0x577DFD]): повторное убийство той же фракции —
    /// `None`, контейнеры не меняются.
    #[test]
    fn a_second_kill_of_the_same_subteam_reports_no_change() {
        let mut runtime = RuntimeEnemies::default();
        runtime.note_kill(&Subteam("syndicate".to_owned()), &Player);
        let before = runtime.name_pairs();
        assert_eq!(
            runtime.note_kill(&Subteam("syndicate".to_owned()), &Player),
            None,
            "пара уже стоит — исхода нет, уведомлять некого"
        );
        assert_eq!(runtime.name_pairs(), before);
    }

    /// **СЛУЧАЙ B3**: именованного убил рядовой подкоманды S — пара имя_жертвы→S.
    #[test]
    fn a_subteam_kill_of_a_named_hero_marks_the_subteam_for_the_name() {
        let mut runtime = RuntimeEnemies::default();
        let outcome =
            runtime.note_kill(&Named("lor".to_owned()), &Subteam("mercenaries".to_owned()));
        assert_eq!(
            outcome,
            Some(KillOutcome::SubteamVsNamed {
                name: "lor".to_owned(),
                subteam: "mercenaries".to_owned()
            })
        );
        assert!(runtime.is_enemy_name_to_subteam("lor", "mercenaries"));
        assert!(runtime.is_enemy_subteam_to_name("mercenaries", "lor"));
        // Чужое имя контейнера не читает.
        assert!(!runtime.is_enemy_name_to_subteam("samlee", "mercenaries"));
    }

    /// **СЛУЧАЙ B1**: оба именованные — исход NamedPair, рантайм-контейнеры НЕ тронуты
    /// (запись пары уходит статическому писателю `set_relation`).
    #[test]
    fn a_named_pair_kill_returns_the_pair_and_touches_no_container() {
        let mut runtime = RuntimeEnemies::default();
        assert_eq!(
            runtime.note_kill(&Named("lor".to_owned()), &Player),
            Some(KillOutcome::NamedPair {
                victim: "lor".to_owned(),
                killer: "player".to_owned()
            })
        );
        assert_eq!(
            runtime.note_kill(&Named("lor".to_owned()), &Named("samlee".to_owned())),
            Some(KillOutcome::NamedPair {
                victim: "lor".to_owned(),
                killer: "samlee".to_owned()
            })
        );
        assert!(
            runtime.is_empty(),
            "B1 пишет статический писатель, а не эти контейнеры"
        );
    }

    /// Молчание обработчика: жертва-игрок, жертва-рядовой от руки рядового, смерть без
    /// сторон — контейнеров не касается никто.
    #[test]
    fn the_cases_the_contract_does_not_write_stay_silent() {
        let mut runtime = RuntimeEnemies::default();
        // Жертва player → выход (первая проверка sub_575330).
        assert_eq!(
            runtime.note_kill(&Player, &Subteam("syndicate".to_owned())),
            None
        );
        assert_eq!(runtime.note_kill(&Player, &Player), None);
        // Рядовой убил рядового — контрактом не производится.
        assert_eq!(
            runtime.note_kill(
                &Subteam("syndicate".to_owned()),
                &Subteam("police".to_owned())
            ),
            None
        );
        assert!(runtime.is_empty());
    }

    /// Раскладка/восстановление (кусок сейва `logic_enemy_detector`): пары выписываются
    /// в порядке ключей и собираются обратно в равные контейнеры.
    #[test]
    fn the_pairs_round_trip_through_the_save_layout() {
        let mut runtime = RuntimeEnemies::default();
        runtime.note_kill(&Subteam("syndicate".to_owned()), &Player);
        runtime.note_kill(&Named("lor".to_owned()), &Subteam("mercenaries".to_owned()));
        let saved = (runtime.name_pairs(), runtime.subteam_pairs());
        assert_eq!(
            saved.0,
            vec![
                ("lor".to_owned(), "mercenaries".to_owned()),
                ("player".to_owned(), "syndicate".to_owned()),
            ],
            "ключи по алфавиту: раскладка детерминирована"
        );
        assert_eq!(
            saved.1,
            vec![
                ("mercenaries".to_owned(), "lor".to_owned()),
                ("syndicate".to_owned(), "player".to_owned()),
            ]
        );
        let restored = RuntimeEnemies::from_pairs(&saved.0, &saved.1);
        assert_eq!(restored, runtime);
    }

    /// ≙ **чистильщик `sub_575CD0`**: `clear` опустошает ОБА контейнера (`+68` и `+80`)
    /// разом — то, что делает тело уведомления `sub_5752B0` на любом спавнер-событии.
    #[test]
    fn clear_erases_both_containers_at_once() {
        let mut runtime = RuntimeEnemies::default();
        runtime.note_kill(&Subteam("syndicate".to_owned()), &Player);
        runtime.note_kill(&Named("lor".to_owned()), &Subteam("mercenaries".to_owned()));
        assert!(!runtime.is_empty());

        runtime.clear();

        assert!(runtime.is_empty(), "sub_575CD0: ни одной пары не осталось");
        assert!(!runtime.is_enemy_pair("player", "syndicate"));
        assert!(!runtime.is_enemy_pair("syndicate", "player"));
        assert!(!runtime.is_enemy_pair("lor", "mercenaries"));
        assert!(
            runtime.name_pairs().is_empty() && runtime.subteam_pairs().is_empty(),
            "сейв-раскладки пустых контейнеров пусты"
        );
        // И писать после стёрки можно как ни в чём не бывало.
        assert_eq!(
            runtime.note_kill(&Subteam("police".to_owned()), &Player),
            Some(KillOutcome::PlayerVsSubteam {
                subteam: "police".to_owned()
            })
        );
    }
}
