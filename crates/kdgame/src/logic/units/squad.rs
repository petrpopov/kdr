//! Отряд игрока: тела, переживающие смену уровня вместо пересоздания из `Scripts/Spawn/<level>.txt`
//! каждого уровня (`logic::transitions`, `level::scene::GameScene::go_through_exit`).
//!
//! # Что восстановлено из оригинала, а что нет
//!
//! **Что именно переживает переход, из бинарника НЕ восстановлено**: рекон упёрся в абстрактную
//! иерархию `PoL::Persistent` (12 конструкторов около `0x62xxxx`, не открывались). Форма — что
//! несёт [`SquadMember`], как [`land`] раздаёт гексы, что при переполнении — собственный выбор
//! порта. Факт корпуса: `SpawnEntry::team == "player"` (`sub_549160`: `player`/`p` → 4) помечает
//! тело отряда.
//!
//! # Не один только протагонист
//!
//! `team == "player"` несёт не только строка `player`: в `cybercenter.txt` и `prison.txt` по ТРИ
//! (`player`/`job`/`tony` и `jerom`/`tony`/`job`; три `prison` — проигравшие спор за зону,
//! замеренный в `logic::spawn_runtime`). Это точки вербовки спутников, но данные не отличают «того
//! самого» протагониста от вербуемого, поэтому берётся каждая строка. Цена: собственный состав
//! уровня виден, только когда НЕ приезжает отряд.
//!
//! # Свежая загрузка и «приезжающая»
//!
//! Модуль не знает, какой уровень начал сеанс. [`Squad::form`] зовётся, когда
//! `level::scene::GameScene` грузится БЕЗ приехавшего отряда — обычно первый уровень
//! запуска, но структурно любой такой (и отладочный `-level`); различает это, а не имя уровня.

use crate::logic::cursor_manager::TargetSide;
use crate::logic::grid::Grid;
use crate::logic::movepoints::{Gait, Stance};
use crate::logic::rng::Lehmer;
use crate::logic::spawn::Section;
use crate::logic::spawn_runtime::{draw_free_hex, Occupancy, PlacedCharacter};
use std::collections::BTreeMap;

/// Значение `SpawnEntry::team`, помечающее тело членом отряда (`sub_549160`: `player`/`p` →
/// константа стороны `4`).
pub const PLAYER_TEAM: &str = "player";

/// Можно ли ВЫБРАТЬ курсором тактики тело стороны `team`: выбор курсора `sub_56ED30` и
/// `SelectCursorMgr::test` независимо гейтят это на `team == 4` ([`PLAYER_TEAM`]); `possess_any` —
/// отладочный флаг (`-possess-any` / `Ctrl+P`, `crate::core::cli::LaunchOptions::possess_any`),
/// снимающий обе проверки. `sub_56B0E0` (установщик выбора) от стороны не зависит — предикат
/// проверяют ДО него.
#[must_use]
pub fn can_select(team: &str, possess_any: bool) -> bool {
    possess_any || team == PLAYER_TEAM
}

/// То же по СТОРОНЕ СЛОВА записи реестра (младший байт, `sub_516670`): выделение носителя обязано
/// видеть сторону, которую ему записала посадка, а она живёт в слове, не в строке расстановки. Байт
/// `4` — отряд игрока ([`crate::logic::registry::TEAM_PLAYER_SQUAD`]).
#[must_use]
pub fn can_select_byte(team_byte: u8, possess_any: bool) -> bool {
    possess_any || team_byte == crate::logic::registry::TEAM_PLAYER_SQUAD
}

/// Грубая [`TargetSide`] по строке `team` таблицы спавна — на ней ветвится
/// `crate::logic::cursor_manager::choose_cursor_manager`. Живёт рядом с [`can_select`], чтобы у
/// разбора `team` был один дом. Всегда [`TargetSide::Player`] или [`TargetSide::Other`], никогда
/// [`TargetSide::Enemy`]: таблица «строка team → сторона» в корпусе не восстановлена.
#[must_use]
pub fn side_of(team: &str) -> TargetSide {
    if team == PLAYER_TEAM {
        TargetSide::Player
    } else {
        TargetSide::Other
    }
}

/// Та же грубая сторона, но по СЛОВУ записи (`sub_516670` = `byte [entity+8]`) — его правят посадка
/// (`sub_515A30`/`sub_518F80`: ничейный носитель принимает сторону севшего) и приём в отряд. Строка
/// [`side_of`] — второй хозяин, и у машины, принявшей сторону отряда, остаётся «none»/«enemy»:
/// селектор курсора, спрашивавший строку, не видел свою машину под курсором (ветка `cmp eax,4` не
/// срабатывала, клик по машине уходил в Landing).
#[must_use]
pub fn side_of_word(team_byte: u8) -> TargetSide {
    if team_byte == crate::logic::registry::TEAM_PLAYER_SQUAD {
        TargetSide::Player
    } else {
        TargetSide::Other
    }
}

/// Всё, что порт несёт о члене отряда через переход. Намеренно меньше [`PlacedCharacter`]:
/// `section` всегда [`Section::People`] ([`Squad::form`]), остальное пересчитывается по прибытии
/// ([`land`]) или теряет смысл без строки `SpawnEntry`.
///
/// # Поза едет вместе с телом
///
/// [`Self::gait`]/[`Self::stance`] — единственные поля НЕ из `SpawnEntry`: живое состояние тела,
/// снятое перед выходом с карты ([`Squad::adopt_poses`]):
/// * {ДИЗ} `sub_545F70` пишет походку в `GraphHuman+44` — поле ТЕЛА, не экрана;
/// * {ВЫВ} слот 3 vtable `GraphHuman` (`sub_547370`) сериализует ровно `+48`/`+44`/`+52`;
/// * {ВЫВ} `UsualLevelEnter` слот 1 (`sub_5107C0`) тел не конструирует, а РАЗМЕЩАЕТ готовые, так
///   что `+44`/`+48` едут вместе с телом.
///
/// Порт тела пересоздаёт из `people.txt`, поэтому позу переносит ЯВНО — иначе конструктор
/// `sub_545720` («шаг / стоя») подменил бы состояние игрока.
#[derive(Debug, Clone, PartialEq)]
pub struct SquadMember {
    /// `sys_name` в `people.txt`, как [`PlacedCharacter::person`].
    pub person: String,
    pub label: String,
    /// Копия из [`PlacedCharacter`], из которого сформирован член, или от вызывающего `land` (имена
    /// слотов — в доке [`crate::logic::spawn_runtime`]).
    pub items: Vec<(&'static str, Vec<String>)>,
    /// `GraphHuman+44` — бег/шаг.
    /// [`Gait::Walk`] у только что сформированного отряда — то, что даёт конструктор тела
    /// (`sub_545720`).
    pub gait: Gait,
    /// `GraphHuman+48` — присед/стойка.
    /// [`Stance::SimpleStand`] по той же причине. ⚠️ Смена стоит **7 MP** (`dword_703EA4`), так что
    /// потерянная при переходе стойка — ещё и потерянные очки хода.
    pub stance: Stance,
    /// **НОМЕР СУЩНОСТИ тела бойца на ТЕКУЩЕЙ карте**, `None` — тела здесь нет. `[ДИЗ 0x516F35: mov
    /// [ecx+4], eax]` у оригинала боец — сама сущность, отряд задан младшим байтом `0x04` слова
    /// записи (`sub_5287F0`). Порту нужен список, но связывать с телами ПОРЯДКОМ нельзя: номера
    /// переиспользуются (`{ДИЗ 0x516EB7..0x516ECC}`), завербованный может получить номер меньше
    /// стартового — позы уехали бы на соседа. ⚠️ Номер действителен НЕ на одну карту: реестр живёт
    /// весь запуск (`crate::level::scene::entities`), тело переживает смену карты В СВОЁМ СЛОТЕ (`[ДИЗ
    /// 0x5107C0]`), номер переезжает как есть: ставят его посадка (`level::scene::seat_bodies`) и
    /// вербовка (`ScriptWorld::squad_add`); переприсвоения на загрузке нет.
    pub body: Option<usize>,
}

impl SquadMember {
    fn from_placed(placed: &PlacedCharacter) -> Self {
        SquadMember {
            person: placed.person.clone(),
            label: placed.label.clone(),
            items: placed.items.clone(),
            // Отряд формируется из СВЕЖЕ расставленных тел, а свежее тело в оригинале — «шаг /
            // стоя» (`sub_545720`); живая поза попадает сюда позже через `Squad::adopt_poses`.
            gait: Gait::default(),
            stance: Stance::default(),
            // Номера сущностей к моменту формирования ещё не выданы (раздаёт реестр посаженным
            // телам); ставит их посадка (`level::scene::seat_bodies` через
            // `PopulationAssembly::squad_member_bodies`).
            body: None,
        }
    }
}

/// Весь отряд игрока — список тел, переживающий любую загрузку `level::scene::GameScene`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Squad {
    pub members: Vec<SquadMember>,
}

impl Squad {
    /// Принадлежит ли `placed` отряду, а не обычному населению уровня: `SpawnEntry::team ==
    /// `[`PLAYER_TEAM`], как ветка `player`/`p` `sub_549160`.
    #[must_use]
    pub fn is_member(placed: &PlacedCharacter) -> bool {
        placed.team == PLAYER_TEAM
    }

    /// Формирует отряд из населения СОБСТВЕННОЙ таблицы спавна уровня — один раз за сеанс, на
    /// уровне, грузящемся БЕЗ приехавшего отряда.
    /// Вступают только тела [`Section::People`]: у `Vehicles`/`Traders` нет таблицы скина/вида
    /// (`spawn_runtime`), нарисовать такого члена нельзя, поэтому ограничение при формировании
    /// избавляет [`land`] от повторной проверки.
    #[must_use]
    pub fn form(placed: &[PlacedCharacter]) -> Self {
        let members = placed
            .iter()
            .filter(|body| body.section == Section::People && Self::is_member(body))
            .map(SquadMember::from_placed)
            .collect();
        Squad { members }
    }

    /// Дописывает в приехавший отряд тело, которое таблица ЭТОЙ карты ставит на сторону игрока (`team == "player"`): у оригинала отряд — это тела стороны `4` в реестре, такая строка встаёт за игрока и без `add_hero`.
    /// Дублей приехавших тут нет: их строки уже отсёк `DoNotSpawnTeammateRule`. `{ДАН}` delichi_l3: `bik14`/`bik22` ставит только таблица, сценарий снимает с карты весь приехавший отряд.
    pub fn join_from_table(&mut self, placed: &PlacedCharacter) {
        self.members.push(SquadMember::from_placed(placed));
    }

    /// Снимает ЖИВУЮ позу с тел и кладёт в отряд — то, что уезжает на следующую карту. `poses` —
    /// тройки `(номер сущности, походка, стойка)` по одной на отрядное тело; каждый боец берёт позу
    /// СВОЕГО тела ([`SquadMember::body`]). ⛔ **Сшивка по порядку была бы дефектом**: `zip`
    /// держался на том, что список тел только рос, а номера ПЕРЕИСПОЛЬЗУЮТСЯ (`[ДИЗ
    /// 0x516EB7..0x516ECC]`) и завербованный может стоять раньше стартового. Тройка с чужим номером
    /// игнорируется, боец без тела оставляет прежнюю позу. ⛔ Вето `sub_514A70` («может ли тело
    /// бежать») здесь НЕ применяется — состояние снимают, не назначают; оно живёт на другом конце
    /// переезда, где у прибывшего тела считается `can_run`
    /// (`crate::level::scene::PopulationPlacement::can_run`) и заменяет бег шагом перегруженному.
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

    /// Отряд целиком в кусок `logic_players` сейва ([`crate::logic::saves::SaveSquad`]; вербовка
    /// переживает сейв/лоад).
    /// Все поля члены уже несут, кроме ключей колонок `items`: в живом типе `&'static str` из
    /// [`crate::logic::spawn::SPAWN_COLUMNS`], в файле String; обратное сведение — [`Self::apply_saved`].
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

    /// Перезаписать отряд приехавшим из сейва — пара к [`Self::saved`].
    /// Ключ колонки, которого нет в [`crate::logic::spawn::SPAWN_COLUMNS`], тихо выбрасывается: именем
    /// колонки расстановки может быть только она (в данных ровно 15), остальное — порча сейва,
    /// молча носить нельзя.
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
                        let column = crate::logic::spawn::SPAWN_COLUMNS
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

/// ≙ абсолютный предел `sub_5C64B0(candidate, 4)`: вступление отвергается, когда в команде игрока
/// уже столько сущностей. `{ПСК}` `предел = 8; … если всего >= 8: отказ`, отказ шлёт
/// `gqs_can_not_add_hero`. ⚠️ ВТОРОЙ, более тесный предел оригинала — 5 на категорию байта `+108` —
/// порт не воспроизводит: что такое `+108`, не установлено (`join_refusal` в
/// [`crate::level::scene::GameScene`]).
pub const SQUAD_LIMIT: usize = 8;

/// Второй, ТЕСНЫЙ предел того же `sub_5C64B0`: не больше стольких тел ОДНОЙ категории. `{ДИЗ}`
/// `0x5C6572 mov edx, 5` / `0x5C6577 cmovne ecx, edx`. Категория — байт `+108`, т.е. отрицание
/// колонки `cannot_dismiss` ([`crate::level::scene::PopulationPlacement::cannot_dismiss`](crate::logic::units::placement::PopulationPlacement::cannot_dismiss)). `{ДАН}`
/// `cannot_dismiss = yes` у `player` и у гостей (ВЗ: `mortimer`, `morgan`), все вербуемые делят
/// вторую категорию ⇒ **игрок плюс пять героев, и сверх них гости — до общего `SQUAD_LIMIT` = 8**
/// (столько же панелей бойцов, [`crate::level::hud::MONITORS`]).
pub const SQUAD_KIND_LIMIT: usize = 5;

/// {РЕШ YOLO «Отряд больше шести»} Предел отряда при включённой опции: сколько РАЗНЫХ героев вообще способны вступить. {ДАН} `add_hero`/`force_add_hero` в `Scripts/acts/*.act` называют 21 имя (anna, arthur, big_bob, bik14, bik22, charly, dinara, fich, husky, jenny, jerom, job, katrin, mack_hero, maxim, morgan, mortimer, moru, oilrill, sintu, tony), плюс сам `player` ⇒ 22; число не 15, как помнил владелец. Часть имён взаимоисключающая по сюжету, так что больше 22 в отряде не бывает по построению. Проверка по данным — тест `yolo_squad_max_equals_the_hero_names_in_the_scripts`.
pub const YOLO_SQUAD_MAX: usize = 22;

/// ≙ объект состава, который возвращает `sub_5CA090()` — `QuestServer + 0x8C`, таблица `sys_id`,
/// РАЗРЕШЁННЫХ в отряд. Это не отряд: имя может лежать здесь целый эпизод до вступления владельца.
///
/// # Это таблица СЧЁТЧИКОВ, а не множество
///
/// `{ДИЗ}` читатель `sub_5CA0A0` ищет имя и сравнивает счётчик узла: «допущен» = **строго
/// положительный**, а не «присутствует»:
///
/// ```text
/// 0x5CA0A6  add ecx, 0x8c          ; the table
/// 0x5CA0AC  call 0x5CB3B0          ; find the node for this string
/// 0x5CA0B5  cmp dword ptr [eax + 0x10], 0
/// 0x5CA0B9  jle нет                ; counter <= 0 -> not admitted
/// ```
///
/// `sub_5C9640` (`0x5C966A lea esi, [ecx + 0x8c]`) увеличивает счётчик, `sub_5CA730` уменьшает;
/// вызывающий у каждой один: `PoL::HeroAct` `0x5D11E0`.
///
/// # ⛔ Пишет КАЖДЫЙ глагол героя — байт-гейт равен `1` в ОБОИХ конструкторах
///
/// `{ДИЗ}` `PoL::HeroAct::update` `0x5D11E0` гейтит запись полем `+9`, и обе фабрики ставят его в
/// `1`:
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
/// ⇒ `add_hero`, `force_add_hero` и `remove_hero` двигают счётчик, какую бы фабрику ни выбрал
/// парсер; фабрики различаются полем `+8` «спросить игрока» — не дело этого типа. Затравки состава
/// нет, он начинается пустым, `add_hero` наполняет его сам; предположение, что пишет только
/// `force_add_hero` (и затравку пишет ненайденный писатель), делало вступление **невозможным для
/// всех двенадцати вербуемых героев**.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeroRoster {
    /// `sys_id` → счётчик узла `QuestServer + 0x8C`, может быть отрицательным (см. [`Self::forbid`]).
    /// Имя допущено при строго положительном счётчике; никогда не появлявшееся и досчитанное до
    /// нуля — один ответ, поэтому нулевые записи выбрасываются (оригинал хранит и пишет их,
    /// `{ДАН}` `("moru", 0)` в сейвах оригинала, — наблюдаемой разницы нет).
    counts: BTreeMap<String, i32>,
}

impl HeroRoster {
    /// Пустой состав — состояние новой игры и оригинала: `sub_5CAC80` очищает таблицу, и ничто её
    /// не засевает.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Состав для сейва: пары «`sys_id`, счётчик» ≙ запись `sub_5CAE80`.
    #[must_use]
    pub fn saved(&self) -> Vec<(String, i32)> {
        self.counts
            .iter()
            .map(|(name, count)| (name.clone(), *count))
            .collect()
    }

    /// Загрузка сейва: состав заменяется записанным (нулевые счётчики выбрасываются, как везде в типе).
    pub fn restore(&mut self, saved: &[(String, i32)]) {
        self.counts = saved
            .iter()
            .filter(|(_, count)| *count != 0)
            .cloned()
            .collect();
    }

    /// ≙ `sub_5C9640` — счётчик `sys_id` растёт на один (`{ДИЗ}` узел по требованию `sub_5CB3B0` /
    /// `sub_5C9300`, затем `inc`). Отвечает, сделало ли это имя допущенным (переход в `> 0`), чтобы
    /// вызывающий отличал «вновь допущен» от «уже был».
    pub fn allow(&mut self, sys_id: &str) -> bool {
        self.step(sys_id, 1)
    }

    /// ≙ `sub_5CA730` — счётчик падает на один. Отвечает, вывело ли это имя ИЗ допущенных. Достижимо
    /// из данных: `remove_hero` 35 раз, его фабрика несёт то же `+9 = 1`. Зажима у нуля НЕТ:
    /// `{ДИЗ}` `0x5CA7B2 dec dword ptr [esi]` без сравнения, так что лишний `remove_hero` оставляет
    /// долг, и следующий `add_hero` гасит его до нуля, не допуская имя (`{ДАН}` `hero_remove_d` в
    /// `biks_adventures.act` снимает `player`, которого `add_hero` не вносил).
    pub fn forbid(&mut self, sys_id: &str) -> bool {
        self.step(sys_id, -1)
    }

    /// Общий шаг [`Self::allow`]/[`Self::forbid`]: `true`, если допуск переменился.
    fn step(&mut self, sys_id: &str, delta: i32) -> bool {
        let count = self.counts.entry(sys_id.to_owned()).or_insert(0);
        let was_admitted = *count > 0;
        *count += delta;
        let admitted = *count > 0;
        if *count == 0 {
            self.counts.remove(sys_id);
        }
        was_admitted != admitted
    }

    /// ≙ `sub_5CA0A0` — проверка, которой открывается путь вступления; зовётся из
    /// `ScriptWorld::squad_add` ([`crate::level::scene::GameScene`]).
    #[must_use]
    pub fn allows(&self, sys_id: &str) -> bool {
        self.count(sys_id) > 0
    }

    /// Сырой счётчик за [`Self::allows`]: `0` для никогда не записанного или досчитанного вниз имени.
    #[must_use]
    pub fn count(&self, sys_id: &str) -> i32 {
        self.counts.get(sys_id).copied().unwrap_or(0)
    }

    /// Все допущенные `sys_id` по порядку — для диагностики и тестов.
    #[cfg(test)]
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.counts.keys().map(String::as_str)
    }

    #[must_use]
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.counts.len()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }
}

/// Единственный [`HeroRoster`] запуска — ≙ синглтон `sub_5CA090()`. Здесь, а не на `GameScene`,
/// потому что **переживает уровень** (процессный акцессор, не поле уровня). На ПОТОК, как синглтон
/// [`crate::logic::pol::runtime`]: игра однопоточна, а `cargo test` даёт каждому тесту свой поток и
/// чистый состав. `init` нет: состав строят акты; стартовое содержимое пусто — `{ДИЗ}` новая игра
/// и загрузка чистят таблицу (`sub_5C2970` → `sub_5CAC80`), а писатель у неё один, акт героя
/// `sub_5D11E0`. `{ДАН}` сейвы оригинала (`tests/fixtures/msav`): на `h_house` состав пуст, `player`
/// в нём не бывает.
pub mod roster {
    use super::HeroRoster;
    use std::cell::RefCell;

    thread_local! {
        /// ≙ объект за `sub_5CA090()`.
        static ROSTER: RefCell<HeroRoster> = RefCell::new(HeroRoster::new());
    }

    /// Выполнить `body` над составом.
    ///
    /// # Panics
    /// При повторном входе (замыкание, зовущее `with`); таких нет.
    pub fn with<R>(body: impl FnOnce(&mut HeroRoster) -> R) -> R {
        ROSTER.with(|cell| body(&mut cell.borrow_mut()))
    }

    /// Прочитать состав без права менять.
    ///
    /// # Panics
    /// При вызове из `with`.
    pub fn peek<R>(body: impl FnOnce(&HeroRoster) -> R) -> R {
        ROSTER.with(|cell| body(&cell.borrow()))
    }

    /// Очистить состав ≙ `sub_5CAC80` (новая игра: кнопка `new` главного меню; загрузка сейва — та
    /// же стёрка перед чтением куска, [`crate::logic::saves::apply`]).
    pub fn reset() {
        ROSTER.with(|cell| *cell.borrow_mut() = HeroRoster::new());
    }
}

/// Сажает отряд на `grid`, разыгрывая каждому бойцу клетку по участку входа `landing_hexes` (клетки
/// точки перехода назначения — `transitions::CrossingPoints::hexes`) и угол.
///
/// # Контракт вызывающего
///
/// * **Занятость.** Каждая выданная клетка помечается занятой в `occupied` до возврата; вызывающий,
///   делящий одну [`Occupancy`] между `land` и
///   [`populate_into`](crate::logic::spawn_runtime::populate_into), не увидит обычное тело и бойца
///   на одной клетке.
/// * **Генератор.** По два жребия на бойца: целочисленный на клетку, вещественный на угол.
///   Передавать ТОТ ЖЕ генератор, которым пойдёт расстановка (у оригинала оба обработчика тянут из
///   одной пары слов `.data`).
/// * **Порядок относительно расстановки — забота вызывающего.** В `level::scene::load_population`
///   `land` идёт ПЕРВЫМ: `{ДИЗ}` `sub_54DD60` — событие пересадки отряда уходит на шину по
///   `0x54E267`, расстановка зовётся по `0x54E294`.
/// * **Пустой `landing_hexes`**: у перехода нет известной точки прибытия (`transitions::arrival`
///   дал `None`) ИЛИ точка объявлена, а сетка её клеток не несёт (поломка данных); различает
///   вызывающий (`load_population` шумит в диагностику). Каждый боец идёт на запасной путь
///   `nearest_unclaimed_hexes` от середины сетки; жребий не тратится (`draw_free_hex` на зоне
///   из нуля клеток генератор не трогает).
/// * **Переполнение и занятые клетки участка**: недостачу закрывают ближайшие свободные клетки
///   сетки к середине участка (`nearest_unclaimed_hexes`) — никого не сажают поверх соседа.
/// * ⛔ **Отряд МОЖЕТ вернуться неполным** — свободных клеток нет на ВСЕЙ сетке: цикл обрывается,
///   вызывающий обязан сравнить длины и назвать потерянных (см. `{ВЫВ}` ниже). На данных
///   недостижимо.
///
/// # Как устроено у оригинала
///
/// `{ДИЗ 0x5107C0…0x510A1E}` — обработчик события 1 (`UsualLevelEnter`, слот 1), его рассылает по
/// шине `sub_54DD60:0x54E267`. Цикл по бойцам — `0x510944…0x510A19` (в конце `jmp 0x510944`), на
/// тело ровно два обращения к генератору. **Список клеток-кандидатов оригинал берёт из payload
/// события** — подтверждено байтами:
///
/// ```asm
/// 0x005107e8  mov edi, [ebp + 0x10]        ; третий аргумент обработчика — payload события
/// 0x005107eb  mov eax, [edi + 4]
/// 0x005107ee  cmp eax, [edi + 8]           ; «вектор пуст?» — начало против конца
/// 0x005107f1  lea ebx, [edi + 4]           ; ebx = &вектор клеток точки входа
/// ```
///
/// ⇒ `ebx` — **указатель на вектор клеток точки входа**, он уходит в слот 8 первым аргументом
/// (`0x51097F`); `sub_515B80` читает `{начало, конец}` вектора зоны — сходится с `0x5107EB`.
/// Параметр `landing_hexes` порта — ровно этот список.
///
/// **Клетка — слот 8, `sub_515B80`, тот же выбор, что у обычной расстановки.** Аргументы кладутся
/// справа налево, ПОСЛЕДНИЙ `push` — ПЕРВЫЙ аргумент:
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
/// ⛔ **`je 0x510a81` — не «пропустить тело», а падение обработчика.** По метке:
///
/// ```asm
/// 0x00510ac4  call 0x403b20                ; сборка исключения mll::debug
/// 0x00510ad9  mov  [ebp - 0x6c], 0x6821b0
/// 0x00510ae0  call 0x63fb92                ; _CxxThrowException
/// 0x00510ae5  cc                           ; int3 — возврата нет
/// ```
///
/// `{ДАН}` строка сообщения — `0x68FC3C` `'UsualLevelEnter: '`, ссылается ровно на `sub_5107C0`. ⇒
/// движок считает «клетка для бойца не нашлась» **невозможным состоянием данных**: валит
/// обработчик.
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
/// `{ДАН}` из образа: `0x702B50` = `0x30000000` = 2⁻³¹ (множитель вещественного жребия,
/// [`crate::logic::rng::Lehmer::next_f32`]), `0x684A04` = `0x40C90FDB` = `6.2831855` — **2π в
/// одинарной точности**. `{ВЫВ}` ⇒ **угол = один вещественный жребий × 2π.** Шаги
/// `0x5109B8…0x5109D7` — то, что делает `Lehmer::next_f32`. **Порядок жребиев на тело: клетка**
/// (целочисленный, внутри `draw_free_hex`), **потом угол** — как у обычной расстановки
/// (`populate_into`: клетка, затем `resolve_direction`). ⚠️ **Граница доказанного.** Дифф-оракла на
/// `sub_5107C0` нет. Выбор клетки доказан исполнением байтов (`oracle/gold/spawn_cell_draw.tsv`, 39
/// строк); что обработчик тянет ровно два жребия в этом порядке — дизассемблер, оракулом не
/// подтверждено.
///
/// # Что здесь — решение ПОРТА
///
/// * `{ВЫВ}` **Градусы.** Оригинал кладёт в слот 11 радианы, порт хранит угол в ГРАДУСАХ
///   (`PlacedCharacter::facing_degrees`) — после умножения на 2π `to_degrees()`. `next_f32()`
///   замкнут сверху на `1.0`, угол лежит в `[0°, 360°]` с ЗАКРЫТЫМ верхом; 360° и 0° — один
///   поворот.
/// * `{ВЫВ}` **Ширина проверки «клетка свободна» — «только центр».** Третий аргумент слота 8
///   оригинал берёт у самого тела: `[ДИЗ 0x510971 call dword ptr [eax + 0xc]` (слот 3 тела),
///   `0x510977 push eax]`. Чем заряжен слот у человека, не видно, поэтому порт передаёт
///   `LANDING_TEST_RINGS` = `0` — `{ВЫВ}`, не прочитанный факт; наблюдаемо совпадает (у человека
///   след — одна клетка). ⛔ Если слот 3 окажется другим, менять здесь. ⚠️ **Единицы разные**:
///   `LANDING_TEST_RINGS` — ЧИСЛО КОЛЕЦ следа, у оригинала КОД РАЗМЕРА, «только центр» там
///   литерал `4` (таблица кодов и `sub_55CB70` — в доке `draw_free_hex`).
/// * `{ВЫВ}` **Запасной путь, когда клетки не нашлось.** Оригинал по `je 0x510a81` **бросает
///   исключение и падает** (`0x510AE0 _CxxThrowException`, `0x510AE5 int3`; строка `0x68FC3C`
///   `'UsualLevelEnter: '`). Порт выбирает ТРЕТЬЕ: сажает бойца на ближайшую незанятую клетку от
///   середины участка (`nearest_unclaimed_hexes`), угол — тем же жребием (потерять бойца или
///   уронить игру недопустимо); у оригинала случай не встречается (участок шире любого отряда).
/// * `{ВЫВ}` **Полностью занятая сетка обрывает посадку, остаток отряда НЕ приезжает** — решение
///   порта: не выдумывать клетку и не сажать двоих на одну (оригинал до этого не доживает).
///   Вызывающий называет потерянных (`level::scene::load_population`). На данных недостижимо.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn land(
    squad: &Squad,
    grid: &Grid,
    landing_hexes: &[usize],
    occupied: &mut Occupancy,
    rng: &mut Lehmer,
) -> Vec<PlacedCharacter> {
    land_with_riders(squad, grid, landing_hexes, occupied, rng, |_| None)
}

/// [`land`], где часть бойцов приехала ВНУТРИ машины ({РЕШ YOLO «Транспорт едет с отрядом»}): `rider_hex` отдаёт клетку их машины, уже посаженной ([`land_vehicles`]). Такой боец встаёт на клетку машины, клетку не занимает и жребиев не тратит: слотов 8 и 11 у пассажира нет (у доремастера `sub_55A360` экипаж не высаживался), курс — машины.
#[must_use]
pub fn land_with_riders(
    squad: &Squad,
    grid: &Grid,
    landing_hexes: &[usize],
    occupied: &mut Occupancy,
    rng: &mut Lehmer,
    rider_hex: impl Fn(&SquadMember) -> Option<(usize, f32)>,
) -> Vec<PlacedCharacter> {
    if squad.is_empty() {
        return Vec::new();
    }
    let anchor = centroid(grid, landing_hexes);
    let mut placed: Vec<PlacedCharacter> = Vec::with_capacity(squad.len());
    for member in &squad.members {
        if let Some((hex, facing_degrees)) = rider_hex(member) {
            placed.push(PlacedCharacter {
                person: member.person.clone(),
                section: Section::People,
                hex,
                position: grid.hexes[hex].center,
                facing_degrees,
                team: PLAYER_TEAM.to_owned(),
                label: member.label.clone(),
                zone: String::new(),
                record: 0,
                items: member.items.clone(),
            });
            continue;
        }
        // Слот 8 оригинала (`sub_515B80`) — та же функция, что выбирает клетку обычному телу.
        // `landing_hexes` — тот же вектор клеток точки входа, что оригинал кладёт ей первым
        // аргументом (`{ДИЗ 0x5107F1}`, `{ДИЗ 0x51097F}`); `LANDING_TEST_RINGS` — решение порта на
        // месте третьего.
        let hex = match draw_free_hex(landing_hexes, occupied, rng, grid, LANDING_TEST_RINGS) {
            Some(hex) => hex,
            // `{ВЫВ}` запасной путь порта: оригинал по `je 0x510a81` бросил бы исключение и упал
            // (`0x510AE0`, `0x510AE5 int3`).
            None => match nearest_unclaimed_hexes(grid, anchor, occupied, 1).first() {
                Some(&borrowed) => borrowed,
                // `{ВЫВ}` ОТДЕЛЬНОЕ решение порта: свободных клеток нет на ВСЕЙ сетке; сажать
                // некуда, выходим, остаток отряда НЕ ПРИЕЗЖАЕТ; вызывающий называет потерянных
                // (`level::scene::load_population`).
                None => break,
            },
        };
        occupied.claim(hex);
        // `0x51098A…0x5109F6`: один бросок ВЕЩЕСТВЕННОГО потока × 2π (`0x684A04` = `0x40C90FDB`).
        // `to_degrees` — шаг ПОРТА (оригинал отдаёт радианы, `PlacedCharacter` хранит градусы). Это
        // готовый угол, НЕ час циферблата: через `facing::facing_degrees_from_clock_hour` его
        // пропускать нельзя.
        let facing_degrees = (rng.next_f32() * std::f32::consts::TAU).to_degrees();
        placed.push(PlacedCharacter {
            person: member.person.clone(),
            section: Section::People,
            hex,
            position: grid.hexes[hex].center,
            facing_degrees,
            team: PLAYER_TEAM.to_owned(),
            label: member.label.clone(),
            // Отряд не из строки таблицы: зоны нет, а `record == 0` ниже — признак «строки не
            // было», по которому смерть не ищет счётчик.
            zone: String::new(),
            record: 0,
            items: member.items.clone(),
        });
    }
    placed
}

/// {РЕШ YOLO «Транспорт едет с отрядом»} Посадка техники отряда на участок входа новой карты. Оригинал 1.64 технику на заходе сносит целиком (`{ДИЗ 0x5107C0}`, снос №3 в [`crate::level::scene`] `level_enter_sweep`); доремастерный `game.exe` её не сносил, а ставил в тот же цикл «клетка + случайный угол» (`{ДИЗ 0x55A360}` 1.04: снос только чужих `(0x700, 0xFFFFFFFB)`, затем обход `(0x700, 15)` подаёт КАЖДОЙ записи слот 8 и слот 11), так что машина выбирала клетку тем же `draw_free_hex`, но с КОДОМ РАЗМЕРА своей записи `tech.txt` (весь след должен быть пуст).
/// `vehicles` — шаблоны посадочных строк ([`PlacedCharacter`] с секцией техники) и число колец следа каждой. Клетку выбирает [`draw_free_hex`] по участку входа; не нашлась — ближайшая от середины участка непроходимо-нестенная клетка, у которой свободен весь след (доремастер на этом падал с «Не хватает места для расстановки», порт не падает); не нашлась и такая — машина не приезжает (последний элемент пары `None`, вызывающий называет потерянных).
/// Каждая посадка тратит тот же жребий, что у людей: клетка, затем угол.
#[must_use]
pub fn land_vehicles(
    vehicles: &[(PlacedCharacter, usize)],
    grid: &Grid,
    landing_hexes: &[usize],
    occupied: &mut Occupancy,
    rng: &mut Lehmer,
) -> Vec<Option<PlacedCharacter>> {
    let anchor = centroid(grid, landing_hexes);
    let mut by_distance: Vec<usize> = (0..grid.hexes.len()).collect();
    by_distance.sort_by(|&a, &b| {
        squared_distance(grid.hexes[a].center, anchor)
            .total_cmp(&squared_distance(grid.hexes[b].center, anchor))
            .then(a.cmp(&b))
    });
    vehicles
        .iter()
        .map(|(template, rings)| {
            let fits = |hex: usize, occupied: &Occupancy| {
                !crate::logic::hex::hex_is_solid(&grid.hexes[hex])
                    && crate::logic::spawn_runtime::footprint_hexes(grid, hex, *rings)
                        .into_iter()
                        .all(|cell| occupied.is_free(cell))
            };
            let hex = draw_free_hex(landing_hexes, occupied, rng, grid, *rings)
                .or_else(|| by_distance.iter().copied().find(|&hex| fits(hex, occupied)))?;
            for cell in crate::logic::spawn_runtime::footprint_hexes(grid, hex, *rings) {
                occupied.claim(cell);
            }
            let facing_degrees = (rng.next_f32() * std::f32::consts::TAU).to_degrees();
            let mut landed = template.clone();
            landed.hex = hex;
            landed.position = grid.hexes[hex].center;
            landed.facing_degrees = facing_degrees;
            Some(landed)
        })
        .collect()
}

/// {РЕШ YOLO «Сохранять машину»} Клетка для машины, брошенной на `hex`: сама `hex`, если весь след свободен и клетка не стена, иначе ближайшая такая (кто-то встал на её место, пока отряда не было). Жребиев не тратит: место запомнено, не выбирается. Занимает след; `None` — места нет на всей сетке.
#[must_use]
pub fn seat_vehicle_near(
    grid: &Grid,
    hex: usize,
    rings: usize,
    occupied: &mut Occupancy,
) -> Option<usize> {
    if hex >= grid.hexes.len() {
        return None;
    }
    let fits = |at: usize, occupied: &Occupancy| {
        !crate::logic::hex::hex_is_solid(&grid.hexes[at])
            && crate::logic::spawn_runtime::footprint_hexes(grid, at, rings)
                .into_iter()
                .all(|cell| occupied.is_free(cell))
    };
    let anchor = grid.hexes[hex].center;
    let chosen = if fits(hex, occupied) {
        hex
    } else {
        let mut by_distance: Vec<usize> = (0..grid.hexes.len()).collect();
        by_distance.sort_by(|&a, &b| {
            squared_distance(grid.hexes[a].center, anchor)
                .total_cmp(&squared_distance(grid.hexes[b].center, anchor))
                .then(a.cmp(&b))
        });
        by_distance.into_iter().find(|&at| fits(at, occupied))?
    };
    for cell in crate::logic::spawn_runtime::footprint_hexes(grid, chosen, rings) {
        occupied.claim(cell);
    }
    Some(chosen)
}

/// Ширина проверки «клетка свободна», с которой [`land`] зовёт [`draw_free_hex`]: `0` — «свободна
/// ли ОДНА центральная клетка».
/// `{ВЫВ}`: у оригинала это третий аргумент слота 8, берётся не из константы, а из слота 3 тела
/// (`{ДИЗ 0x510971}`, `{ДИЗ 0x510977}`); чем тот заряжен у человека — не прочитано.
const LANDING_TEST_RINGS: usize = 0;

/// Центр мировых позиций `hexes` или центр ВСЕЙ сетки при пустом `hexes` (когда — см. [`land`]);
/// `[0.0; 3]` только для сетки без гексов вовсе — в данных нет, но значение лучше деления на ноль.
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

/// `need` гексов `grid`, которые [`Occupancy::is_free`] оставляет свободными, ближайшие к `anchor`
/// первыми (квадрат расстояния), ничьи — по возрастанию индекса сетки (детерминизм при любом
/// округлении float). Сам гексы НЕ занимает — занимает [`land`]. Меньше `need` возвращается, только
/// когда свободных меньше на ВСЕЙ сетке. [`land`] просит ПО ОДНОМУ гексу и читает пустой ответ как
/// «сетка полна» {ВЫВ}: прекращает посадку, остаток отряда не приезжает. Паник и выдуманных гексов
/// нет.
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

    /// Сетка из `count` гексов на прямой с шагом `10.0` — достаточно различимо, чтобы поиск
    /// ближайшего имел однозначный ответ.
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

    // `is_member` / `form` — мутация: ключ — team, а не section или что-то иное.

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

    // `can_select` — гейт выбора: тело чужой стороны по умолчанию невыбираемо и ДОЛЖНО стать
    // выбираемым, как только включён отладочный флаг (прямое требование пользователя, на котором
    // стоит регрессионный тест).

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
            // Тело `Vehicles`/`Traders` нарисовать нельзя (нет данных скина/вида), поэтому даже (в
            // данных не встречающееся) `team == "player"` в отряд не вступает.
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

    /// Свежий отряд стоит там, где оставляет конструктор тела (`sub_545720`: шаг / стоя); мутант с
    /// бегом по умолчанию ломается здесь.
    #[test]
    fn a_freshly_formed_member_walks_and_stands_like_a_new_body() {
        let squad = Squad::form(&[placed("player", "player", Section::People)]);
        assert_eq!(squad.members[0].gait, Gait::Walk);
        assert_eq!(squad.members[0].stance, Stance::SimpleStand);
    }

    /// Ради чего поля заведены: живая поза снимается с тел и уезжает с отрядом — обе оси, точными
    /// значениями, адресно; сдвиг на соседа тест не переживёт.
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

    /// Рассинхрон не паникует и не сдвигает позу на соседа: поза чужого номера отбрасывается, боец
    /// без своей позы остаётся при прежней.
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

    /// Поза уезжает по НОМЕРУ тела, а не по месту бойца в списке. `{ДИЗ 0x516EB7..0x516ECC}`
    /// добавление отдаёт первый свободный слот, завербованный может занять номер МЕНЬШЕ стартового,
    /// а в [`Squad::members`] он последний; тела выдаются по возрастанию номера
    /// (`GameScene::squad_body_indices`). ⛔ КРАСНЕЕТ на сшивке по порядку: `player` в теле `7`,
    /// вступивший позже `job` — в `2`; обход даст `2, 7`, и `zip` вручил бы позу `job`'а игроку.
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

    /// Боец, чьего тела на карте нет вовсе, позу не теряет и чужую не забирает.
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

    /// Отряд, чьи бойцы связаны с телами номерами `1, 2, 3, …` — порядок и номера СОВПАДАЮТ; на
    /// этом сшивка по порядку выглядит рабочей.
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

    /// Генератор с известными состояниями обоих потоков — те же числа во всех проверках, где жребий
    /// не предмет, но `land` его требует.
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
        // Участок из одной клетки: `Lehmer::next_below(1)` жребия не тратит, клетка известна
        // заранее — проверка про место, а не про жребий.
        let placed = land(&squad, &grid, &[1], &mut fresh(&grid), &mut stream());
        assert_eq!(placed[0].team, PLAYER_TEAM);
        assert_eq!(placed[0].hex, 1);
        assert_eq!(placed[0].position, grid.hexes[1].center);
        assert_eq!(placed[0].section, Section::People);
    }

    /// Приехавший боец **больше не** берёт угол «нет данных о направлении»: у оригинала обработчик
    /// пересадки бросает вещественный жребий и умножает на 2π (`{ДИЗ 0x51098A…0x5109F6}`). Раньше
    /// тест утверждал ОБРАТНОЕ (угол равен сентинелу `resolve_direction("")`);
    /// пусть в истории файла видно, что смена намеренная.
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

        // ⚠️ Эта строка покраснеть НЕ МОЖЕТ: угол по построению в `[0, 360]`, а сентинел
        // `resolve_direction("")` — `0.0` «нет данных», путь к нему из `land` закрыт; ловит
        // `assert_eq!` выше.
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
        // 5 гексов на прямой с шагом 10; отряд из 4 против участка [0, 1] обязан занять ещё 2
        // ближайших свободных (по расстоянию до центра участка 5.0): 2 и затем 3 или 4 — РАЗНЫЕ
        // между собой и с [0, 1].
        let grid = line_grid(5);
        let squad = squad_of(&["a", "b", "c", "d"]);
        let placed = land(&squad, &grid, &[0, 1], &mut fresh(&grid), &mut stream());
        let hexes: BTreeSet<usize> = placed.iter().map(|body| body.hex).collect();
        assert_eq!(hexes.len(), 4, "no member may share a hex with another");
        assert!(hexes.contains(&0) && hexes.contains(&1));
    }

    #[test]
    fn overflow_prefers_the_hex_nearest_the_landing_patchs_centroid() {
        // Участок — одна клетка 0 (x=0), её берёт первый боец (жребий на участке из одной клетки не
        // бросается). Второму в участке клетки нет, и запасной путь обязан выдать БЛИЖАЙШУЮ к
        // середине участка — индекс 1 (x=10), а не 4 (x=40).
        let grid = line_grid(5);
        let squad = squad_of(&["a", "b"]);
        let placed = land(&squad, &grid, &[0], &mut fresh(&grid), &mut stream());
        assert_eq!(placed[0].hex, 0);
        assert_eq!(placed[1].hex, 1);
    }

    #[test]
    fn a_distance_tie_is_broken_by_ascending_grid_index() {
        // Гекс 1 (x=10) — участок входа; гексы 0 (x=0) и 2 (x=20) РОВНО равноудалены от него:
        // меньший индекс выигрывает детерминированно.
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

    /// Тот же вход И ТО ЖЕ состояние генератора — тот же ответ.
    /// Вторая половина условия перестала быть тавтологией: `land` тянет жребии, повторяемость
    /// держится на том, что генератор заводят в ту же позу.
    #[test]
    fn landing_is_deterministic_for_the_same_inputs_and_the_same_generator_pose() {
        let grid = line_grid(9);
        let squad = squad_of(&["a", "b", "c", "d", "e"]);
        let first = land(&squad, &grid, &[0, 1], &mut fresh(&grid), &mut stream());
        let second = land(&squad, &grid, &[0, 1], &mut fresh(&grid), &mut stream());
        assert_eq!(first, second);
    }

    // `land` + общая Occupancy — мутация: отряд не должен садиться на гекс, который уже занял
    // обычный расставленный, и обязан помечать занятые гексы, чтобы последующий вызывающий с той же
    // Occupancy их видел.

    #[test]
    fn a_squad_skips_a_landing_hex_an_earlier_populate_pass_already_claimed() {
        // Участок [1, 2]; гекс 1 уже занят (как будто `populate_into` посадил туда NPC против ТОЙ
        // ЖЕ Occupancy): отряд занимает 2, затем берёт ближайший свободный вместо гекса 1.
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

    // Состав — `sub_5CA090()`.

    /// Стартовое состояние сказано вслух: **пусто**. `{ДИЗ}` новая игра чистит таблицу
    /// (`sub_5C2970` → `sub_5CAC80`), а писатель у неё один — акт героя `sub_5D11E0`; `{ДАН}` сейв
    /// оригинала на `h_house` (`tests/fixtures/msav/save2.sav`) несёт пустой состав.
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
        assert!(
            !roster.forbid("job"),
            "второй раз допуск уже снят -- ответ «не переменился»"
        );
        assert_eq!(
            roster.count("job"),
            -1,
            "но счётчик уходит в долг: {{ДИЗ}} 0x5CA7B2 dec"
        );
        assert!(!roster.allows("job"));
    }

    /// Состав сравнивается ТОЧНО, как `operator<` `std::string` во множестве оригинала; рекон про
    /// свёртку имён ничего не говорит, и мы ничего не сворачиваем.
    #[test]
    fn roster_names_are_matched_exactly() {
        let mut roster = HeroRoster::new();
        roster.allow("Job");
        assert!(roster.allows("Job"));
        assert!(!roster.allows("job"));
    }

    /// Синглтон — тот, что спросит `add_hero`, и тестовый поток стартует с пустым.
    #[test]
    fn the_roster_singleton_starts_empty_and_remembers_what_is_written_to_it() {
        roster::reset();
        assert!(roster::peek(HeroRoster::is_empty));
        roster::with(|roster| roster.allow("loris"));
        assert!(roster::peek(|roster| roster.allows("loris")));
        roster::reset();
        assert!(!roster::peek(|roster| roster.allows("loris")));
    }

    // Клетка и угол приехавшего тела — ЖРЕБИЙ (`{ДИЗ 0x51096F…0x5109F6}`, разбор в [`land`]). Три
    // проверки: клетка зависит от генератора, угол зависит от генератора и лежит в круге, порядок
    // жребиев на тело — сначала клетка, потом угол.

    /// Порядковая выдача («голова списка свободных») дала бы на всех состояниях генератора ОДНУ
    /// клетку; жребий обязан давать разные.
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

    /// Угол берётся из ВЕЩЕСТВЕННОГО потока и зависит только от него: участок из одной клетки,
    /// целочисленный жребий не тратится (`Lehmer::next_below(1)`).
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

    /// Порядок жребиев на ОДНО тело: сначала целочисленные (клетка, внутри `draw_free_hex`), затем
    /// ровно один вещественный (угол).
    /// Сверяется генератор ЦЕЛИКОМ (оба потока): лишний или пропущенный жребий любого вида роняет
    /// проверку.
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
        // Весь участок [0, 1] уже занят: отряд всё равно приземляется на ближайший гекс ВНЕ участка
        // (индекс 2).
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

    /// YOLO «Отряд больше шести»: сейв порта несёт отряд любого размера до предела ([`YOLO_SQUAD_MAX`]) и отдаёт его назад целиком, в том же порядке.
    #[test]
    fn a_squad_past_six_survives_the_save_round_trip() {
        let names: Vec<String> = (0..YOLO_SQUAD_MAX).map(|n| format!("hero_{n}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let squad = squad_of(&refs);
        let saved = squad.saved();
        assert_eq!(saved.members.len(), YOLO_SQUAD_MAX);
        let text = serde_json::to_string(&saved).expect("json");
        let back: crate::logic::saves::SaveSquad = serde_json::from_str(&text).expect("parse");
        let mut restored = squad_of(&[]);
        restored.apply_saved(&back);
        assert_eq!(restored.len(), YOLO_SQUAD_MAX);
        assert_eq!(restored.members, squad.members);
    }
}
