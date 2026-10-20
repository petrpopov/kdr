//! Кампания: эпизод, фаза, таблица выходов уровня и список ЗАПРЕЩЁННЫХ уровней.
//!
//! ≙ кампанийная половина `SpawnDetail::UsualSpawner`, синглтона `dword_70FD74` (`sub_549A90`, ctor
//! `sub_548F90`, 0x70 байт, vtable `0x692A8C`, 13 слотов).
//!
//! # Флага «уровень доступен» нет, есть список ЗАПРЕЩЁННЫХ
//!
//! `{ПСК+ДИЗ}` `sub_549CF0` (слот 10, `SetLevelEnabled(name, enabled)`) стирает `name` из
//! глобального `std::vector<std::string>` (`dword_70FD80`/`70FD84`/`70FD88`) и при `enabled == 0`
//! кладёт обратно: уровень запрещён, пока ПРИСУТСТВУЕТ в списке. `sub_548F90` вектор не трогает
//! (BSS), строит восемь строк `exit[]` (`+4…+99`) и строку «откуда пришли» `+100` (`[ДИЗ
//! 0x548FED]`, [`Campaign::current_level`]); в новой игре список ПУСТ.
//!
//! `{ДАН}` Рано срабатывает один `disable_level`: `__sys.act:591` `strigger start_skycity =
//! context(hall,0) : … & disable_level(spaceport)`, плюс шлюзы монорельса/аэробуса
//! (`_monorail.act`, `_airbus.act`) счётчиком хода.
//!
//! # Почему отдельный синглтон, не поле `PolRuntime`
//!
//! В оригинале ДВА глобала: спавнер `dword_70FD74` и сервер квестов `dword_711328`. Экран перехода
//! и загрузчик спрашивают СПАВНЕР (`sub_526E50` пересчитывает сетку, `sub_566740` «может ли отряд
//! уйти»), не скриптовый движок.
//!
//! # Чего модуль НЕ делает
//!
//! `sub_549CF0` ещё и переписывает маску активных зон выхода текущей карты (`cur = *(dword_70FC4C +
//! 16)`, `sub_534040(dword_70FC4C, enabled ? cur | mask : ~mask & cur)`). Маска принадлежит УРОВНЮ,
//! поэтому вторую половину делает акт, зовущий
//! [`crate::logic::pol::world::ScriptWorld::refresh_exit_mask`] сразу после
//! [`Campaign::set_level_enabled`]: **обе обязательны**, иначе шлюз `_monorail.act` не закроется до
//! загрузки карты.

use crate::logic::alignment::Relation;
use crate::logic::levels::{LevelTable, SLOTS};
use std::cell::RefCell;

/// Литерал, который `levels.txt` пишет в пустой слот. `{ПСК}` `sub_5498A0` сравнивает с ним явно, рядом с проверкой пустой строки: оба написания значат «выхода нет».
pub const NO_EXIT: &str = "none";

/// Глобальное состояние кампании: то, что переживает смену уровня и идёт в кусок `logic_spawner` сейва. ≙ поля `UsualSpawner` плюс три глобала, которые он читает и пишет.
/// Кусок сейва `sub_54AE70` (слот 1) пишет их в порядке: эпизод, фаза, текущий уровень, восемь выходов, сложность, затем число запрещённых уровней и их имена, чем и доказано, что здесь «переживает уровень».
/// Сложность (`dword_70FD70`, слоты 5/6) здесь: `{ДИЗ 0x54AE70}` пишет её в кусок сейва между восемью выходами и числом запрещённых уровней, `{ДИЗ 0x54BF90}` (слот 6) ставит её и тут же очищает список запрещённых.
/// Источник: новая игра берёт `game.type` конфига (`{ДИЗ 0x50E530}`, ветка `a1 == 0`), загрузка — число из сейва; потребитель `sub_50D980` читает геттер `sub_549F10` (`return dword_70FD70`), а не конфиг.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Campaign {
    /// `dword_70FD6C`. Пишется ТОЛЬКО из `levels.txt` через [`Campaign::enter_level`]; акта, ставящего эпизод, нет.
    episode: i32,
    /// `dword_70FD68`. Пишет акт `phase(N)` (слот 3, `sub_54BFD0`) и сбрасывает в 0 [`Campaign::enter_level`] при смене эпизода.
    phase: i32,
    /// Имя уровня, на котором кампания.
    ///
    /// Подпись «`spawner+100`» неверна: `{ДИЗ 0x548FE0…0x549009}` ctor: `lea ecx,[ebx+0x64]` (=
    /// `this+100`), `push 0x70FD8C`, `call [0x681778]`: `+100` **присваивается из `unk_70FD8C`**
    /// (пишут слоты 7/8 при уходе) и очищается `mov ecx,0x70FD8C` / `call [0x681AD0]`. `[ДИЗ
    /// 0x54DF89 lea edi,[ebx+0x64]` → `0x54E106 push 0x692AF4` (`"> с уровня <"`) → `0x54E113 push
    /// edi]`: `sub_54DD60` печатает его после «с уровня», то есть `spawner+100` — уровень, С
    /// КОТОРОГО пришли (у порта [`Campaign::pending_entry`]). Это поле пишет только
    /// [`Campaign::enter_level`].
    current_level: String,
    /// `spawner+4 … +99`: восемь клеток `exit_N` строки `levels.txt` текущего уровня, прочитанных `sub_54B930` в собственные строки спавнера.
    exits: [String; SLOTS],
    /// `dword_70FD80 … +88`: ЗАПРЕЩЁННЫЕ уровни в порядке вставки; в новой игре пусто.
    blocked: Vec<String>,
    /// `unk_70FD8C`: уровень, ИЗ которого идёт отряд; ставят слоты 7/8 перед сменой уровня, потребляет конструктор следующего спавнера как ключ поиска `entry_N`.
    pending_entry: Option<String>,
    /// Отношения, которые поставил скрипт, в порядке постановки. Поля оригинала нет: там менеджер фракций `sub_576080()` глобален и просто их держит («отношения переживают уровень»). Порт перечитывает `Scripts/Logic/alignment.txt` на каждой
    /// загрузке уровня, и переопределения надо проиграть поверх свежеразобранной таблицы; ради этого журнал здесь.
    alignment_overrides: Vec<(String, String, Relation)>,
    /// Рантайм-контейнеры `EnemyDetector` (синглтон `dword_710E5C`, писатель `sub_575330`): «убил члена фракции → вся фракция враг». Состояние ВТОРОГО синглтона рядом с менеджером фракций: переживает уровень и пишется в сейв отдельным куском
    /// `logic_enemy_detector`; порт держит его здесь по той же причине, что и overrides (тот же синглтон, время жизни, кусок сейва). Читатели — [`crate::level::scene::GameScene::is_hostile_to_player`] и [`crate::level::scene::GameScene::hostile_between`].
    enemy_detector: crate::logic::alignment::RuntimeEnemies,
    /// `dword_70FD70`: сырое `game.type` кампании (0..3, всё прочее — как 3). Слот 5 `GetDifficulty` `0x549F10` отдаёт его расстановке; пишут слот 6 (новая игра) и чтение куска сейва.
    difficulty: i32,
    /// «Первая фраза» 1.8: множества «сказана» и «уже говорили» ([`crate::logic::first_phrase`]).
    /// Глобальны, как менеджер `game.exe` (`FirstPhraseManagerImp`, синглтон `dword_6CDD5C`),
    /// стираются сменой эпизода ([`Self::enter_level`]), едут в сейве.
    first_phrase: crate::logic::first_phrase::FirstPhraseMemory,
}

impl Default for Campaign {
    fn default() -> Self {
        Self {
            episode: 0,
            phase: 0,
            current_level: String::new(),
            exits: Default::default(),
            blocked: Vec::new(),
            pending_entry: None,
            alignment_overrides: Vec::new(),
            enemy_detector: Default::default(),
            // Зарегистрированное умолчание `game.type` (`sub_48FC80("game.type", 2)`).
            difficulty: 2,
            first_phrase: Default::default(),
        }
    }
}

impl Campaign {
    /// Кампания в начале новой игры: эпизод 0, фаза 0, уровня нет, запрещённых нет. ≙ `sub_548F90`: строит восемь строк выходов и строку «откуда пришли» на `+100` (не `current_level`) и оставляет BSS-вектор запрещённых нетронутым, то есть пустым.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Слот 2, `GetPhase()` `0x549F30`: `return dword_70FD68`. Читает `ContextCondition` (`sub_62EB50`) вторым аргументом `context(level, N)`.
    #[must_use]
    pub const fn phase(&self) -> i32 {
        self.phase
    }

    /// Слот 5, `GetDifficulty()` `0x549F10`: `return dword_70FD70` — сырое `game.type` кампании.
    #[must_use]
    pub const fn difficulty(&self) -> i32 {
        self.difficulty
    }

    /// Слот 6, `0x54BF90`: `dword_70FD70 = a1`, затем список запрещённых уровней очищается (`dword_70FD84 = dword_70FD80`). Зовёт `sub_50E530(0)` — новая игра — с `sub_48F550("game.type")`.
    pub fn begin_new_game(&mut self, game_type: i32) {
        self.difficulty = game_type;
        self.blocked.clear();
    }

    /// Слот 3, `SetPhase(n)` `0x54BFD0`: `dword_70FD68 = n`, затем событие спавнера #2.
    ///
    /// Присваивание, не приращение. `{ПСК}` `sub_630210` (`PoL::PhaseAct::Do`) передаёт литерал
    /// скрипта `*(int*)(this + 12)`. `{ДАН}` 16 вызовов, значения 1..5. Событие
    /// (`sub_50F660(&dword_70FD78, spawner, 2, 0)`) — подписка `ContextCondition` по виду 13; в
    /// порте граф условий перевычисляет [`crate::logic::pol::runtime::PolRuntime`] на следующем
    /// факте. На нём же забываются обиды: событие 2 доходит до `EnemyDetectionObserver`, чьё
    /// `sub_5752B0` стирает контейнеры (`sub_575CD0`, ≙ [`RuntimeEnemies::clear`](crate::logic::units::alignment::RuntimeEnemies::clear)).
    pub fn set_phase(&mut self, n: i32) {
        self.phase = n;
        self.enemy_detector.clear();
    }

    /// Слот 4, `GetEpisode()` `0x549F20`: `return dword_70FD6C`. Читает `EpisodeCondition` (`sub_62F0E0`, `GetEpisode() == const`).
    #[must_use]
    pub const fn episode(&self) -> i32 {
        self.episode
    }

    /// Уровень, на котором кампания: строка, которую отдаёт `sub_522AE0()`. `spawner+100` здесь не то поле (уровень, с которого пришли, см. [`Campaign::current_level`]): `{ДИЗ 0x522B02…0x522B2B}` `sub_522AE0` спавнера не касается:
    /// `call 0x403F60` (мир) → слот `+0x20` → слот `+0x5C`, строку отдаёт мир.
    #[must_use]
    pub fn current_level(&self) -> &str {
        &self.current_level
    }

    /// Восемь клеток `exit_N` текущего уровня, как их пишет `levels.txt` (включая `none`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn exits(&self) -> &[String; SLOTS] {
        &self.exits
    }

    /// Слот 10, `SetLevelEnabled(name, enabled)` `0x549CF0`, **только первая половина**.
    /// `{ПСК+ДИЗ}`:
    ///
    /// ```text
    /// erase every occurrence of `name` from the vector   (sub_548920 = find, then an erase loop)
    /// if (enabled == 0) push_back(name)                  // forbidden == PRESENT in the list
    /// mask = 0; for (i = 0..7) if (exit[i] == name) mask |= 1 << i
    /// cur = *(dword_70FC4C + 16)
    /// sub_534040(dword_70FC4C, enabled ? (cur | mask) : (~mask & cur))
    /// ```
    ///
    /// Три последние строки — вторая половина, её делает вызывающий (`logic::pol::act_campaign`) в
    /// том же акте через
    /// [`ScriptWorld::refresh_exit_mask`](crate::logic::pol::world::ScriptWorld::refresh_exit_mask).
    /// Имена сравниваются побайтно (`operator==` на `std::string`). `{ДАН}` все аргументы
    /// `enable_level`/`disable_level` и ячейки `level` в `levels.txt` в нижнем регистре.
    pub fn set_level_enabled(&mut self, name: &str, on: bool) {
        self.blocked.retain(|blocked| blocked != name);
        if !on {
            self.blocked.push(name.to_owned());
        }
    }

    /// В списке запрещённых ли уровень. ≙ `sub_548C40(begin, end, name) != 0`, то есть `std::count` (читался цикл и счётчик `++i`, а не имя).
    #[must_use]
    pub fn is_blocked(&self, name: &str) -> bool {
        self.blocked.iter().any(|blocked| blocked == name)
    }

    /// Запрещённые уровни в порядке вставки: то, что кусок сейва пишет после их числа.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn blocked(&self) -> &[String] {
        &self.blocked
    }

    /// Слот 9, `QueryExit(mask, out_name)` `0x5498A0`: «открыт ли этот выход и куда ведёт?».
    ///
    /// `{ПСК}` Для ПЕРВОГО взведённого бита `i`: 1) бит есть в `*(dword_70FC4C + 16)` (маска
    /// активных зон карты); 2) `exit[i]` не пуст и не [`NO_EXIT`]; 3) `sub_548C40(begin, end,
    /// exit[i]) == 0`, назначение НЕ запрещено; ответ — имя НАЗНАЧЕНИЯ. Проверка 1 — дело
    /// вызывающего (маска живёт на уровне, `dword_70FC4C` — мир из `.grid`):
    /// [`CrossingPoints`](crate::logic::transitions::CrossingPoints), `GameScene::party_exit`;
    /// `mask` уже пересечена с картой. Какой бит «первый», не наблюдаемо (`sub_526E50` —
    /// `QueryExit(1 << k, 0)`, `sub_566740` — одна зона по построению, `mask != 0 && mask != -1`);
    /// порт идёт с бита 0 вверх.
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

    /// Слоты 7 и 8: `ChangeLevel(to, from)` `0x549EB0` и `ChangeLevel(to)` `0x549ED0`. `{ПСК}` слот
    /// 8 (`level(X)`):
    ///
    /// ```text
    /// unk_70FD8C = sub_522AE0();            // remember the name of the CURRENT level
    /// sub_50F660(&dword_70FD78, spawner, 0, newLevel);   // spawner event #0
    /// sub_523B10(newLevel);                 // the departure itself
    /// ```
    ///
    /// `{ПСК}` слот 7 (`movie(X, level)`): `unk_70FD8C = from; sub_523B10(to);`: то же с названной
    /// точкой входа; `from` — `None` для слота 8, `Some(...)` для 7. Сам уход: `sub_523B10`
    /// передаёт имя менеджеру экранов (`sub_46AD10` → `dword_70D3F4` → `sub_479C70`), у порта
    /// [`ScriptWorld::request_level`](crate::logic::pol::world::ScriptWorld::request_level).
    /// Событие спавнера #0 в порте не имеет эквивалента (подписчик не выяснен); это единственная
    /// разница слотов.
    pub fn change_level(&mut self, to: &str, from: Option<&str>) {
        let entry = from.unwrap_or(&self.current_level).to_owned();
        eprintln!("kdrport campaign: level change to {to} (arriving from {entry})");
        self.pending_entry = Some(entry);
    }

    /// Уровень, из которого идёт отряд: `unk_70FD8C`, читает спавнер следующего уровня.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn pending_entry(&self) -> Option<&str> {
        self.pending_entry.as_deref()
    }

    /// Часть слота 11, `Spawn(...)` `0x54DD60`: прочитать строку уровня из `levels.txt`, сохранить
    /// или сбросить фазу, записать новый эпизод. `{ПСК}` те же строки, что цитирует разведка:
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
    /// Фаза живёт внутри эпизода: переживает смену уровня и обнуляется в другом эпизоде. `{ДАН}`
    /// четыре эпизода: 0 (нижний город), 1 (гигамаркет/верхний), 2 (небесный город), 3 (станция);
    /// между ними через `*_temp` и `movie(episodeN, level)`. `v18 != v19` — итераторы, читаются как
    /// «записи есть»; порт: «строка найдена». Без строки выходы пусты и фаза сбрасывается, как
    /// `else` при `sub_54B930 == 0`.
    pub fn enter_level(&mut self, name: &str, levels: &LevelTable) {
        let row = levels.get(name);
        let episode = row.map_or(self.episode, |entry| entry.episode);
        // Событие 1 спавнера несёт байт «эпизод сменился» (`sub_58D610`: `v51[0] = dword_6CBAB0 !=
        // эпизод`); подписчик `sub_4FDB30` менеджера первой фразы по нему стирает «сказанные».
        if self.episode != episode {
            self.first_phrase.reset();
        }
        if row.is_some() && self.episode == episode {
            // Фаза остаётся.
        } else {
            self.phase = 0;
        }
        self.episode = episode;
        self.current_level = name.to_owned();
        self.exits = std::array::from_fn(|slot| {
            row.and_then(|entry| entry.exits[slot].clone())
                .unwrap_or_else(|| NO_EXIT.to_owned())
        });
        // Обиды забываются на построении уровня: слот 11 (`sub_54DD60`) рассылает событие 4 (`{ДИЗ 0x54E25B}`, ДО события 1 `UsualLevelEnter` `0x54E274`), его уведомление `sub_5752B0` стирает контейнеры обид (`sub_575CD0`,
        // ≙ [`RuntimeEnemies::clear`]). Хвост ЛОАДА СЕЙВА возвращает кусок `logic_enemy_detector` поверх стёрки ([`Self::apply_saved_enemy_detector`], зовёт `GameScene::open`):
        // у оригинала `sub_5744A0` (Load) идёт ПОСЛЕ построения и побеждает его.
        self.enemy_detector.clear();
    }

    /// Записать отношение, поставленное скриптом, чтобы следующая загрузка уровня могла его проиграть. Оригинал сам по себе этого не делает (менеджер фракций глобален); это способ порта получить то же время жизни от таблицы, которую он перечитывает на уровень.
    pub fn push_alignment(&mut self, a: &str, b: &str, relation: Relation) {
        self.alignment_overrides
            .push((a.to_owned(), b.to_owned(), relation));
    }

    /// Все отношения, поставленные скриптом, в порядке постановки; загрузчик уровня проигрывает их поверх свежеразобранного `alignment.txt`.
    #[must_use]
    pub fn alignment_overrides(&self) -> &[(String, String, Relation)] {
        &self.alignment_overrides
    }

    /// Рантайм-контейнеры `EnemyDetector` на чтение (читатели враждебности сцены).
    #[must_use]
    pub fn enemy_detector(&self) -> &crate::logic::alignment::RuntimeEnemies {
        &self.enemy_detector
    }

    /// Рантайм-контейнеры `EnemyDetector` на запись (эквивалент обработчика смерти `sub_575330` в сцене).
    pub fn enemy_detector_mut(&mut self) -> &mut crate::logic::alignment::RuntimeEnemies {
        &mut self.enemy_detector
    }

    /// Память первой фразы 1.8 на чтение.
    #[must_use]
    pub fn first_phrase(&self) -> &crate::logic::first_phrase::FirstPhraseMemory {
        &self.first_phrase
    }

    /// Память первой фразы 1.8 на запись.
    pub fn first_phrase_mut(&mut self) -> &mut crate::logic::first_phrase::FirstPhraseMemory {
        &mut self.first_phrase
    }

    /// Снять кампанию в сериализуемый снимок [`crate::logic::saves::SaveCampaign`]: кусок `logic_spawner` (слот 1 `sub_54AE70`) плюс отношения менеджера фракций; порядок полей повторяет порядок записи куска.
    #[must_use]
    pub fn saved(&self) -> crate::logic::saves::SaveCampaign {
        crate::logic::saves::SaveCampaign {
            episode: self.episode,
            phase: self.phase,
            current_level: self.current_level.clone(),
            exits: self.exits.clone(),
            blocked: self.blocked.clone(),
            pending_entry: self.pending_entry.clone(),
            difficulty: Some(self.difficulty),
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
            first_phrase: self.first_phrase.clone(),
        }
    }

    /// Перезаписать кампанию из сейва: вторая половина лоада куска `logic_spawner`. Тихая запись (куски перезаписывают поля, ничего не рассылая); события спавнера и перерасчёт масок выходов — работа вызывающего лоад.
    pub fn apply_saved(&mut self, saved: &crate::logic::saves::SaveCampaign) {
        self.episode = saved.episode;
        self.phase = saved.phase;
        self.current_level = saved.current_level.clone();
        self.exits = saved.exits.clone();
        self.blocked = saved.blocked.clone();
        self.pending_entry = saved.pending_entry.clone();
        // Сейвы порта старше этого поля сложности не несут: остаётся значение, поставленное новой игрой.
        if let Some(difficulty) = saved.difficulty {
            self.difficulty = difficulty;
        }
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
        self.first_phrase = saved.first_phrase.clone();
    }

    /// Перезаписать ТОЛЬКО рантайм-контейнеры обид из сейва: хвост тракта лоада.
    ///
    /// У оригинала экран загрузки строит уровень ОБЫЧНЫМ входом (событие 4 спавнера стирает обиды, [`Self::enter_level`]) и только ПОТОМ куски перезаписывают состояние: `sub_5744A0` (Load) возвращает `logic_enemy_detector` из файла,
    /// и обиды из сейва переживают загрузку. Порт применяет куски ДО построения (свежая расстановка обязана пройти вето восстановленных списков убитых), поэтому ЭТА половина куска возвращается после построения.
    /// Кампания целиком не перезаписывается: построение уже пересчитало эпизод/фазу/выходы из `levels.txt`, и перезапись откатила бы их к моменту сохранения.
    pub fn apply_saved_enemy_detector(&mut self, saved: &crate::logic::saves::SaveEnemyDetector) {
        self.enemy_detector = crate::logic::alignment::RuntimeEnemies::from_pairs(
            &saved.name_to_subteams,
            &saved.subteam_to_names,
        );
    }
}

thread_local! {
    /// ≙ `dword_70FD74` плюс три глобала рядом. Per THREAD, а не per process (как в [`crate::logic::pol::runtime`]): игра ведёт логику в одном потоке, так что в рантайме это одно и то же, а `cargo test` даёт каждому тесту чистую кампанию без порядка между тестами.
    static CAMPAIGN: RefCell<Option<Campaign>> = const { RefCell::new(None) };
}

/// Начать кампанию, если её нет: ≙ `sub_549A90`, создающая спавнер по первому требованию. Разовое: существующая не трогается (вторая стёрла бы запрещённые уровни и фазу).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn init() {
    CAMPAIGN.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(Campaign::new());
        }
    });
}

/// Сделать что-то с кампанией, начав её, если никто не начал. # Panics: при повторном входе (замыкание, снова зовущее `with`); такого нет.
pub fn with<R>(body: impl FnOnce(&mut Campaign) -> R) -> R {
    CAMPAIGN.with(|cell| {
        let mut slot = cell.borrow_mut();
        body(slot.get_or_insert_with(Campaign::new))
    })
}

/// Прочитать кампанию без права менять. `None`, пока никто не создал: сам не создаёт, чтобы читатель не решал, когда кампания стартует.
pub fn peek<R>(body: impl FnOnce(&Campaign) -> R) -> Option<R> {
    CAMPAIGN.with(|cell| cell.borrow().as_ref().map(body))
}

/// Выбросить кампанию: новая игра и старт любого теста.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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

    /// Первая фраза 1.8: память едет в сейве (и через JSON), смена уровня внутри эпизода её не
    /// трогает, смена эпизода стирает (`sub_4FDB30`, байт события 1 спавнера).
    #[test]
    fn the_first_phrase_memory_rides_the_save_and_dies_with_the_episode() {
        let levels = two_episodes();
        let mut campaign = Campaign::new();
        campaign.enter_level("h_house", &levels);
        campaign.first_phrase_mut().mark_said("bartolomiu");
        campaign.first_phrase_mut().meet("bartolomiu");
        let json = serde_json::to_string(&campaign.saved()).expect("json");
        let saved: crate::logic::saves::SaveCampaign = serde_json::from_str(&json).expect("json");
        let mut restored = Campaign::new();
        restored.apply_saved(&saved);
        assert_eq!(restored.first_phrase(), campaign.first_phrase());
        restored.enter_level("china_town", &levels);
        assert!(
            restored.first_phrase().said.contains("bartolomiu"),
            "тот же эпизод"
        );
        restored.enter_level("prison", &levels);
        assert!(restored.first_phrase().is_empty(), "новый эпизод");
    }

    /// Слот 6 (`0x54BF90`): новая игра ставит сложность и очищает список запрещённых; умолчание — 2 («Реальность»).
    #[test]
    fn a_new_game_sets_the_difficulty_and_clears_the_forbidden_list() {
        let mut campaign = Campaign::new();
        assert_eq!(campaign.difficulty(), 2, "умолчание game.type");
        campaign.set_level_enabled("freezone", false);
        campaign.begin_new_game(3);
        assert_eq!(campaign.difficulty(), 3);
        assert!(campaign.blocked().is_empty());
    }

    /// Сложность идёт в сейв и возвращается из него; сейв порта без поля оставляет текущую.
    #[test]
    fn the_difficulty_round_trips_through_the_save_chunk() {
        let mut campaign = Campaign::new();
        campaign.begin_new_game(0);
        let mut saved = campaign.saved();
        assert_eq!(saved.difficulty, Some(0));
        let mut restored = Campaign::new();
        restored.apply_saved(&saved);
        assert_eq!(restored.difficulty(), 0);
        saved.difficulty = None;
        restored.begin_new_game(1);
        restored.apply_saved(&saved);
        assert_eq!(restored.difficulty(), 1, "старый сейв поля не несёт");
    }

    /// В новой игре ничего не запрещено: ответ, ради которого модуль.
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
        // Слот 3 говорит `none`, слоты 4..8 пусты по той же причине.
        assert_eq!(campaign.query_exit(1 << 2), None);
        assert_eq!(campaign.query_exit(1 << 7), None);
        // Маска без битов не называет выхода; как и маска вне восьми слотов.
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

    /// Проход стирания идёт на ОБЕИХ ветках `sub_549CF0`: уровень, запрещённый дважды, в списке один раз, и один `enable_level` его снимает.
    #[test]
    fn forbidding_the_same_level_twice_files_it_once() {
        let mut campaign = Campaign::new();
        campaign.set_level_enabled("spaceport", false);
        campaign.set_level_enabled("spaceport", false);
        assert_eq!(campaign.blocked(), ["spaceport"]);
        campaign.set_level_enabled("spaceport", true);
        assert!(campaign.blocked().is_empty());
    }

    /// Список запрещённых глобален: ему всё равно, на каком уровне кампания.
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

    /// Уровень, которого нет в `levels.txt`, сбрасывает фазу и не оставляет выходов: `else`-ветка `sub_54DD60`, где `sub_54B930` ответил 0.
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

    /// Слот 8 запоминает, откуда пришли; слоту 7 это сказано прямо.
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

    /// Рантайм-контейнеры `EnemyDetector` едут через сейв-снимок кампании (кусок `logic_enemy_detector`): «отношения от убийств переживают уровень».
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
        // Новая кампания: пустые контейнеры.
        assert!(Campaign::new().enemy_detector().is_empty());
    }

    /// Обиды забываются на спавнер-событиях: построение уровня (слот 11 `sub_54DD60` → событие 4) и `SetPhase` (слот 3 `sub_54BFD0` → событие 2) доходят до уведомления `sub_5752B0` и стирают контейнеры (`sub_575CD0`):
    /// «убил члена фракции → фракция враг ДО КОНЦА ЗАХОДА НА КАРТУ/ФАЗУ».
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

    /// Акт `alignment(...)` (статический писатель `sub_577D30`) рантайм-обиды НЕ стирает: чистильщик `sub_575CD0` живёт только на спавнер-событиях. «samlee___3 мирит с наёмниками» работает лишь в пределах захода; на построении следующего уровня стёрка придёт.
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

    /// Сейв: хвост лоада возвращает кусок `logic_enemy_detector` ПОВЕРХ стёрки построения, порядок оригинала («сначала строят: событие 4 стирает, потом `sub_5744A0` перезаписывает»); обиды из сейва переживают загрузку.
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

    /// Фаза, которую `enter_level` ставит для уровня таблицы (стенд: 0, строка есть, эпизод не менялся).
    fn campaign_phase_after_enter(levels: &LevelTable, name: &str) -> i32 {
        let mut campaign = Campaign::new();
        campaign.enter_level(name, levels);
        campaign.phase()
    }
}
