//! Фракции: `Scripts/Logic/alignment.txt` и вопрос «это мой враг?».
//!
//! # Два похожих файла, которые разные
//!
//! `alignment.txt` (14 строк: `subteam`, `enemies`, `friends`, `name`, `description`) — БОЕВОЙ граф. Его ключи `subteam` те же, что `Scripts/Spawn/ai.txt` кладёт в свою колонку `subteam`, так расставленное тело входит во фракцию ([`super::ai_table`]).
//! `forces.txt` (13 строк: `sys_name`, `name`, `type`, `description`) НЕ та же таблица под другим именем: это справочник фракций журнала (`JournalDetail::ForceInfo`, читает `sub_518FB0`). Измерено: одинаково написаны только `syndicate`, `army`, `trade_coalition`, `player` и `new_order`;
//! `police`/`htpd`, `s_service`/`securityservice`, `crusader`/`crusaders`, `mercenaries`/`freehunters` — разные строки. Здесь её никто не читает.
//!
//! # Что строит движок и что спрашивает
//!
//! `sub_576C80` (RTTI-тип `EnemyDetector`) читает `alignment.<subteam>.name/.enemies/.friends`, делит две колонки списков по пробелам, литерал `none` считает пустым списком и держит врагов и друзей в двух отдельных контейнерах.
//! `sub_5767A0` — вопрос: резолвит обе сущности в узлы подкоманд и отвечает true, только когда второй есть в собственном списке врагов ПЕРВОГО. **Различие `human_type` (`player`/`enemy`/`civilian`) необходимо, но не достаточно**: враждебность решает этот граф, а не код стороны.
//! Колонка `friends` оригиналом разбирается, но её не читает ничто, что нашла разведка; здесь она несётся, чтобы данные не терялись молча.
//!
//! # Коды отношений
//!
//! `GameLogicDetail::PrintForceRelationChange` (`sub_510CB0`) называет их: `0` нейтрально, `1` враг, `2` друг. Вторым независимым способом решено: `[ДИЗ]` `0x631AB0` — конструктор `PoL::AlignmentAct`: пишет `&PoL::AlignmentAct::vftable`
//! и превращает третий аргумент скрипта в поле, которое тело акта передаёт писателю:
//!
//! ```text
//! "friends" | "friend" | "friendly"      -> *(this+12) = 2
//! "enemy"   | "enemies" | "hostile"      -> *(this+12) = 1
//! "neutral" | "neutrals" | "neutrally"   -> *(this+12) = 0
//! (anything else)                        -> *(this+12) is never written
//! ```
//!
//! Отчёт разведки (`docs/audit/recon-script-06-campaign.md` §Вопрос 6 и §5 п.4) утверждает обратное (`1 = friends`, `2 = enemy`): он прочитал писатель `sub_577D30` по псевдокоду и перепутал два контейнера. `[ДИЗ]` решает: `0x577E15` направляет `rel == 1` в `sub_577B90`,
//! пишущую контейнер `this+0x28`, а `0x577E18` отправляет `rel == 2` в `sub_577C60`, пишущую `this+0x34`. Контейнер `this+0x28` — ВРАГИ: его читают вопросы враждебности (`[ДИЗ]` `sub_5767A0` по `0x5767E4` и `sub_576A80` по `0x576AF7`, оба `this + 10` dword = байт `0x28`). Так что `1` и есть враг.
//!
//! Отношение в рантайме меняет акт `alignment(a,b,rel)` через [`Alignment::set_relation`] и убийство через [`RuntimeEnemies`] (второй писатель, ниже).

use std::collections::{BTreeMap, BTreeSet};

use super::table::{Table, TableError};

/// Единственная фракция, которую движок ищет ПО ИМЕНИ: `sub_576A80` строит ответ из `enemies[ id["player"] ]`, литерал `"player"` пушится прямо в теле ([ДИЗ] `0x576A80`, строка и в `EnemyDetector::sub_575330`).
/// Это ПЕРВАЯ строка поставляемого `alignment.txt`, поэтому важен счётчик id: [ДИЗ] `0x576360` — `mov dword ptr [ecx+0x40], 1` до загрузчика, id начинаются с ЕДИНИЦЫ. С нуля `player` получил бы `0`, и собственная охрана `sub_576A80` `pid == 0` выключила бы боевой режим на всю игру.
pub const PLAYER_FACTION: &str = "player";

/// Коды отношений, которые оригинал называет в своей строке лога.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Neutral,
    Enemy,
    Friend,
}

impl Relation {
    /// Код, под которым оригинал печатает отношение: нейтрально `0`, враг `1`, друг `2`.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            Relation::Neutral => 0,
            Relation::Enemy => 1,
            Relation::Friend => 2,
        }
    }

    /// Обратное к [`Self::code`]; `None` для кода, которого оригинал не называет.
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

/// Одна строка: подкоманда и два списка, которые она объявляет.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Faction {
    pub subteam: String,
    /// Делится по пробелам; литерал `none` даёт ПУСТОЙ список, не из одного элемента.
    pub enemies: Vec<String>,
    /// Разобрано, потому что разбирает оригинал; не читается ничем (док модуля).
    pub friends: Vec<String>,
    /// Локализованное отображаемое имя как есть.
    pub name: String,
}

/// Весь граф.
#[derive(Debug, Clone, Default)]
pub struct Alignment {
    factions: Vec<Faction>,
    by_subteam: BTreeMap<String, usize>,
}

impl Alignment {
    /// Разобрать `alignment.txt` из сырых байтов файла.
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
            // Первая строка побеждает, как `super::ai_table` разрешает свои дубли. Оригинал строит узел `std::map` на строку, вставка в `std::map` оставляет пришедший первым ключ; но ни одна строка данных подкоманду не повторяет, так что игра не проверяет ни одно чтение.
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

    /// Строка подкоманды, или `None`, когда в файле такой фракции нет.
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

    /// Перечисляет ли `subject` `other` среди собственных врагов. `false`, когда `subject` вообще неизвестная фракция (неизвестное имя врагов не объявляет).
    #[must_use]
    pub fn is_enemy(&self, subject: &str, other: &str) -> bool {
        self.get(subject)
            .is_some_and(|f| f.enemies.iter().any(|e| e == other))
    }

    /// Тот же поиск как [`Relation`]: [`Relation::Enemy`], когда `subject` перечисляет `other` врагом, [`Relation::Friend`], когда другом, иначе [`Relation::Neutral`]. ОТСТУПЛЕНИЕ: ветка FRIEND — чтение порта: собственный вопрос оригинала «враг ли» список друзей не смотрит.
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

    /// Поставить отношение между двумя фракциями В ОБЕ стороны. ≙ тело `PoL::AlignmentAct` `sub_631CD0`: берёт менеджер фракций и дважды зовёт писателя `sub_577D30`, как `(A, B, rel)` и как `(B, A, rel)`; поэтому кампания пишет
    /// `alignment(police,player,neutral)` и `alignment(player,syndicate,neutral)` без видимой разницы: порядок имён не важен.
    ///
    /// Имя не из этой таблицы — молчаливый no-op, тот же ответ, что даёт [`Self::is_enemy`] и что у оригинала: `[ДИЗ]` `0x577D5B test esi, esi` / `0x577D5D je` и `0x577D63 test eax, eax` / `0x577D65 je` сразу выходят из `sub_577D30`, когда любой id вернулся `0`,
    /// а id начинаются с `1` ([`PLAYER_FACTION`]). В поставляемой кампании срабатывает часто: `alignment(...)` называет 25 разных подкоманд в `.act`, а в `alignment.txt` строка лишь у 14: `crazy_bot`, `htpd`, `freehunters`, `hostage` и ещё десять не делают ничего, как у оригинала.
    pub fn set_relation(&mut self, a: &str, b: &str, relation: Relation) {
        self.set_one_way(a, b, relation);
        self.set_one_way(b, a, relation);
    }

    /// Одна половина [`Self::set_relation`]: один вызов `sub_577D30`. `[ДИЗ]` `0x577DFD cmp esi, [ebp+0x10]` / `0x577E00 je`: ничего не происходит, когда отношение уже стоит. Иначе `0x577E0C call 0x575D70` сперва убирает пару из ОБОИХ контейнеров субъекта
    /// (этот вызов и есть `neutral`, у которого своего контейнера нет), и только затем `0x577E29`/`0x577E1E` добавляют её в список врагов или друзей.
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

    /// Что ПИСАТЕЛЬ считает текущим отношением (намеренно не [`Self::relation`]). `[ДИЗ]` `sub_577D30` строит его в два шага, второй затирает первый: `0x577DAB mov edx, 1` / `0x577DB0 cmovne esi, edx` по контейнеру врагов, затем `0x577DF5 mov edx, 2` / `0x577DFA cmovne esi, edx` по контейнеру друзей.
    /// Пара, оказавшаяся в обоих списках, читается здесь как FRIEND, а [`Self::relation`], моделирующий вопрос враждебности `sub_5767A0` (друзей не смотрит), прочтёт ENEMY; расходятся они только на данных, которых нет, и разведены, потому что это две разные функции оригинала.
    ///
    /// Публична: слушатель строки отношения (`GameLogicDetail::PrintForceRelationChange`, `sub_510CB0`) должен спрашивать ТОГО ЖЕ читателя, по которому гейтится писатель ([ДИЗ 0x577DFD `cmp esi, [ebp+0x10]` / je]), чтобы знать, сменилось ли направление: `crate::level::scene::GameScene::set_alignment` сравнивает его до и после [`Self::set_relation`](Self::set_relation).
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

/// Разбить одну ячейку `enemies`/`friends`: литерал `none` — пустой список, лишние пробелы пустых записей не дают.
#[must_use]
pub fn split_list(cell: &str) -> Vec<String> {
    if cell == "none" {
        return Vec::new();
    }
    cell.split_whitespace().map(|s| s.to_owned()).collect()
}

/// Кто убил и кого убили: резолв типа сущности и имени, как его делает слот 1 `EnemyDetector` `sub_575330` (писатель «убил члена фракции → вся фракция враг»; синглтон `dword_710E5C`, подписан кодом `3` шины менеджера ctor'ом `sub_573B50`). Тип — байт стороны `sub_516670` (`*(e+8)`), имя — ИМЯ ФРАКЦИИ:
/// тип `4` — литерал [`PLAYER_FACTION`], типы `2`/`8` — слот 3 контекста подкоманды (`sub_4FB390` = `*(e+0x14)`, имя из `label → ai.txt → subteam`): Лор и рядовой боевик несут одно «syndicate», Тору-торговец «trade_coalition». Контекста нет (`civ → none`):
/// сущность в вопросах враждебности не участвует вовсе.
///
/// В порту резолв делает [`crate::level::scene::GameScene::engine_kill_side`]: сторона из СЛОВА записи (тот же второй хозяин, что у [`crate::logic::registry`]), имя — колонка `subteam` расстановки (`s_a` → `syndicate`). Имя героя (`lor`, `samlee`) в резолве `sub_575330` НЕ участвует:
/// таких строк в `alignment.txt` нет (кроме «фракции-одиночки» `samlee`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillSide {
    /// Сторона игрока (байт `4`).
    Player,
    /// Именованный герой: собственное имя, а не подкоманда.
    Named(String),
    /// Рядовой NPC: имя его подкоманды.
    Subteam(String),
}

/// Что решил [`RuntimeEnemies::note_kill`]: какой случай контракта сработал. Сцене нужен исход, потому что УВЕДОМЛЕНИЯ (строка ленты, `0x23`, событие `9`) у неё свои.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KillOutcome {
    /// СЛУЧАЙ B1: оба именованные (герой/герой, герой/игрок): враждебность ПАРЫ в обе стороны. Пишется тем же писателем, что скриптовый акт ([`Alignment::set_relation`] ≙ `sub_577D30` ×2): те же контейнеры, тот же слушатель строк
    /// (`PrintForceRelationChange`, `sub_510CB0`), тот же хвост (`0x23` + событие `9`). Имя вне `alignment.txt` писатель молча отказывает, как `id == 0` у оригинала.
    NamedPair {
        /// Имя жертвы.
        victim: String,
        /// Имя убийцы (`"player"` для стороны игрока).
        killer: String,
    },
    /// СЛУЧАЙ B2 (главный): игрок убил рядового подкоманды `subteam`: рантайм-пара `"player"` → `subteam` в контейнерах [`RuntimeEnemies`]; вся подкоманда — враг.
    PlayerVsSubteam {
        /// Подкоманда жертвы.
        subteam: String,
    },
    /// СЛУЧАЙ B3: именованного убил рядовой подкоманды `subteam`: пара `victim_name` → `subteam`.
    SubteamVsNamed {
        /// Имя жертвы.
        name: String,
        /// Подкоманда убийцы.
        subteam: String,
    },
}

/// Рантайм-контейнеры `EnemyDetector`, которые растут от УБИЙСТВ (`sub_575330`): вторые руки менеджера фракций рядом со статической таблицей [`Alignment`].
///
/// Смерть члена фракции от руки игрока объявляет врагом ВСЮ его фракцию без единого `alignment()` в скриптах (подтверждено байтами `sub_575330`). У оригинала это ДВЕ пары контейнеров менеджера, и запрос `sub_5767A0` выбирает между ними по типам сторон:
/// имя↔имя → `+40`, имя↔подкоманда → `+68`, подкоманда↔имя → `+80`, подкоманда↔подкоманда → `+92`. Здесь живут ДВА, которых достаточно обоим читателям порта (`sub_576130` «враг ли увиденный player-стороне» и парный запрос `sub_5767A0`); имя↔имя контейнера нет:
/// случай B1 порт пишет статическим писателем ([`Alignment::set_relation`], тот же `sub_577D30`), подкоманда↔подкоманда контрактом `sub_575330` не производится вовсе.
///
/// Состояние — поле глобального синглтона `dword_710E5C`: живёт поверх уровней и пишется в сейв секцией `logic_enemy_detector` (`sub_5744A0`; `sub_50EC10`, кусок 235). То же время жизни даёт поле [`crate::logic::campaign::Campaign::enemy_detector`]: кампания переживает уровень,
/// её [`crate::logic::campaign::Campaign::saved`] — кусок сейва.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeEnemies {
    /// `this+68`: имя → подкоманды, объявленные врагами этому имени (`"player"` → `syndicate`).
    name_to_subteams: BTreeMap<String, BTreeSet<String>>,
    /// `this+80`: подкоманда → имена, объявленные врагами этой подкоманде: обратное направление того же факта (подкоманда должна уметь СПРОСИТЬ про игрока: цели ИИ `sub_573620` идут через парный запрос в обе стороны). Пишется всегда ВМЕСТЕ с `name_to_subteams` одним вызовом `note_kill`.
    subteam_to_names: BTreeMap<String, BTreeSet<String>>,
}

/// Вставить пару; отвечает, НОВО ли значение для ключа: гейт «фактической смены» ([ДИЗ `0x577DFD`] оригинала: no-op никого не уведомляет).
fn insert_pair(map: &mut BTreeMap<String, BTreeSet<String>>, key: &str, value: &str) -> bool {
    map.entry(key.to_owned())
        .or_default()
        .insert(value.to_owned())
}

impl RuntimeEnemies {
    /// ≙ `sub_575330`, случай B1/B2/B3: записывает рантайм-контейнеры и отвечает, ЧТО случилось. `None` — «движок молчит»: жертва игрок (первая проверка обработчика), пара без игрока и без героя, или повтор уже стоящей пары (повторное убийство бойца уже враждебной фракции не пишет ни строки, ни события).
    /// Случай B1 контейнеры НЕ трогает: запись уходит статическому писателю, сцене остаётся вызвать путь [`Alignment::set_relation`]; исход возвращён для неё.
    pub fn note_kill(&mut self, victim: &KillSide, killer: &KillSide) -> Option<KillOutcome> {
        // Жертва player → выход (контракт `sub_575330`).
        if *victim == KillSide::Player {
            return None;
        }
        match (victim, killer) {
            // B2 (главный): игрок убил рядового подкоманды S: "player"→S в обе стороны.
            (KillSide::Subteam(subteam), KillSide::Player) => {
                let fresh = insert_pair(&mut self.name_to_subteams, PLAYER_FACTION, subteam);
                insert_pair(&mut self.subteam_to_names, subteam, PLAYER_FACTION);
                fresh.then(|| KillOutcome::PlayerVsSubteam {
                    subteam: subteam.clone(),
                })
            }
            // B3: именованного убил рядовой подкоманды S: имя жертвы→S.
            (KillSide::Named(name), KillSide::Subteam(subteam)) => {
                let fresh = insert_pair(&mut self.name_to_subteams, name, subteam);
                insert_pair(&mut self.subteam_to_names, subteam, name);
                fresh.then(|| KillOutcome::SubteamVsNamed {
                    name: name.clone(),
                    subteam: subteam.clone(),
                })
            }
            // B1: оба именованные (герой/игрок, герой/герой): исход уходит писателю пар.
            (KillSide::Named(victim), KillSide::Player) => Some(KillOutcome::NamedPair {
                victim: victim.clone(),
                killer: PLAYER_FACTION.to_owned(),
            }),
            (KillSide::Named(victim), KillSide::Named(killer)) => Some(KillOutcome::NamedPair {
                victim: victim.clone(),
                killer: killer.clone(),
            }),
            // Прочие сочетания контрактом `sub_575330` не производятся: жертва-рядовой от руки чужого рядового никого ни к кому не записывает.
            _ => None,
        }
    }

    /// ≙ читатель `sub_576130` для рядового (тип `8`): «враг ли увиденный player-стороне»: подкоманда увиденного сидит в контейнере `+68` имени. Пустая подкоманда не враг никогда (как у статической таблицы).
    #[must_use]
    pub fn is_enemy_name_to_subteam(&self, name: &str, subteam: &str) -> bool {
        !subteam.is_empty()
            && self
                .name_to_subteams
                .get(name)
                .is_some_and(|set| set.contains(subteam))
    }

    /// Обратное направление того же вопроса (`+80`): подкоманда спрашивает про имя; так цели ИИ `sub_573620` сводят подкоманду с игроком/героем.
    #[must_use]
    pub fn is_enemy_subteam_to_name(&self, subteam: &str, name: &str) -> bool {
        !name.is_empty()
            && self
                .subteam_to_names
                .get(subteam)
                .is_some_and(|set| set.contains(name))
    }

    /// Парный запрос без знания, КТО из двух имя, а кто подкоманда: контейнеры подсказывают устройство пары. Направление одностороннее (`a` спрашивает про `b`), как у [`Alignment::is_enemy`].
    #[must_use]
    pub fn is_enemy_pair(&self, a: &str, b: &str) -> bool {
        self.is_enemy_name_to_subteam(a, b) || self.is_enemy_subteam_to_name(a, b)
    }

    /// Пары `+68` (имя, подкоманда) в порядке ключей: раскладка для куска сейва `logic_enemy_detector`.
    #[must_use]
    pub fn name_pairs(&self) -> Vec<(String, String)> {
        flatten_pairs(&self.name_to_subteams)
    }

    /// Пары `+80` (подкоманда, имя): вторая раскладка того же куска.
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

    /// ≙ чистильщик `sub_575CD0`: стереть все обиды разом. У оригинала это тело уведомления `sub_5752B0` слота 1 (vtable `EnemyDetectionObserver` `0x6942AC`), подписанного ctor'ом `sub_573B50` (`sub_549830`) на СУБЪЕКТ СПАВНЕРА (`dword_70FD78`/`70FD7C`):
    /// любое спавнер-событие (построение уровня `sub_54DD60`, событие 4; `SetPhase` `sub_54BFD0`, событие 2; `sub_54BF60`, событие 3; смена уровня `sub_549ED0`, событие 0; скриптовый спавн-акт `sub_54B1B0`, произвольный код, зовут `sub_4794E0`/`sub_5287F0`/`sub_630350`)
    /// доходит до этого тела и обнуляет контейнеры. Смысл: «убил члена фракции → фракция враг ДО КОНЦА ЗАХОДА НА КАРТУ/ФАЗУ»; именованная таблица (`alignment.txt` + акты) живёт всегда и прощения не требует.
    ///
    /// Контейнера `+92` (подкоманда↔подкоманда) у порта нет, стирать нечего. Вызовы живут в точках спавнер-событий порта: [`crate::logic::campaign::Campaign::enter_level`] (построение), [`crate::logic::campaign::Campaign::set_phase`] (фаза) и акт `spawnz` (`logic::pol::act_entity`);
    /// событий 3 и 0 шва у порта нет (смена уровня подменяется следующим построением, где стирается то же самое). Хвост ЛОАДА СЕЙВА возвращает кусок `logic_enemy_detector` поверх этой стёрки ([`crate::logic::campaign::Campaign::apply_saved_enemy_detector`]):
    /// у оригинала `sub_5744A0` (Load) идёт ПОСЛЕ построения и побеждает его.
    pub fn clear(&mut self) {
        self.name_to_subteams.clear();
        self.subteam_to_names.clear();
    }

    /// Пусты ли оба контейнера: тестовый шов и гейт сейв-раскладок.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.name_to_subteams.is_empty() && self.subteam_to_names.is_empty()
    }
}

/// Раскладка одной карты в отсортированный список пар: порядок записи куска сейва.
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

    /// Поиск ОДНОСТОРОННИЙ: читает собственный список врагов СУБЪЕКТА и ничего больше. Данные несут настоящую асимметричную пару: `syndicate` называет `trade_coalition` врагом, а у `trade_coalition` строки здесь нет вовсе; симметричная реализация
    /// (`enemies(a).contains(b) || enemies(b).contains(a)`) проходит все взаимные пары ниже и падает только на этой.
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
        // Взаимные пары держатся в обе стороны.
        assert!(a.is_enemy("player", "police"));
        assert!(a.is_enemy("police", "player"));
        // И дружба не вражда ни в одну сторону.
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

    /// `alignment(a,b,enemy)` пишет ОБЕ строки: акт зовёт `sub_577D30` дважды.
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

    /// У `neutral` своего контейнера нет: это удаление из обоих списков, которое делает `sub_575D70`; оно обязано снимать и дружбу, и вражду.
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

    /// Смена стороны переносит пару из одного списка в другой, а не оставляет в обоих.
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

    /// Запись уже стоящего отношения ничего не меняет и не дублирует имя в списке.
    #[test]
    fn setting_the_relation_that_already_holds_is_a_no_op() {
        let mut a = sample_table();
        let before = a.get("player").unwrap().enemies.clone();
        a.set_relation("player", "police", Relation::Enemy);
        assert_eq!(a.get("player").unwrap().enemies, before);
    }

    /// Подкоманда, которую таблица не объявляла, — молчаливый отказ на ОБЕИХ позициях аргумента; кампания на это опирается: `alignment(player,htpd,enemy)` называет подкоманду, для которой в `alignment.txt` нет строки.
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

    // `RuntimeEnemies`: движковый писатель `sub_575330`.

    use KillSide::{Named, Player, Subteam};

    /// СЛУЧАЙ B2 (главный): игрок убил рядового подкоманды S: рантайм-пара «player»→S в ОБОИХ контейнерах, читатель `sub_576130` отвечает «враг».
    #[test]
    fn a_player_kill_of_a_subteam_member_turns_the_subteam_hostile() {
        let mut runtime = RuntimeEnemies::default();
        // Статика молчит (syndicate НЕ в enemies строки player): вся враждебность из контейнера.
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

    /// Гейт «фактической смены» ([ДИЗ 0x577DFD]): повторное убийство той же фракции даёт `None`, контейнеры не меняются.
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

    /// СЛУЧАЙ B3: именованного убил рядовой подкоманды S: пара имя_жертвы→S.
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

    /// СЛУЧАЙ B1: оба именованные: исход NamedPair, рантайм-контейнеры НЕ тронуты (запись пары уходит статическому писателю `set_relation`).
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

    /// Молчание обработчика: жертва-игрок, жертва-рядовой от руки рядового, смерть без сторон: контейнеров не касается никто.
    #[test]
    fn the_cases_the_contract_does_not_write_stay_silent() {
        let mut runtime = RuntimeEnemies::default();
        // Жертва player → выход (первая проверка `sub_575330`).
        assert_eq!(
            runtime.note_kill(&Player, &Subteam("syndicate".to_owned())),
            None
        );
        assert_eq!(runtime.note_kill(&Player, &Player), None);
        // Рядовой убил рядового: контрактом не производится.
        assert_eq!(
            runtime.note_kill(
                &Subteam("syndicate".to_owned()),
                &Subteam("police".to_owned())
            ),
            None
        );
        assert!(runtime.is_empty());
    }

    /// Раскладка/восстановление (кусок сейва `logic_enemy_detector`): пары выписываются в порядке ключей и собираются обратно в равные контейнеры.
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

    /// ≙ чистильщик `sub_575CD0`: `clear` опустошает ОБА контейнера (`+68` и `+80`) разом, как тело уведомления `sub_5752B0` на любом спавнер-событии.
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
