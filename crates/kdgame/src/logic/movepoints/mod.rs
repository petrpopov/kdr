//! Арифметика очков движения (MP): сколько стоит один гекс, с чем тело начинает ход, во что обходится взятый гекс, сколько стоит маршрут (и что бывает, когда не по карману), отдельные счётчики поворота и смены позы.
//! Чистая логика: тело вдоль пути водит [`super::movement`], баланс ОДИН на тело (живой `i32`, как `stats[+0x0C]` оригинала) хранит `crate::level::scene::PopulationPlacement::current_mp`.
//! Все формулы берутся из [`super::unit_inv::UnitInv`] (`Scripts/pol/unit_inv.txt`), не зашиваются.
//!
//! # Адреса оригинала, которые воспроизводит модуль
//!
//! * [`mp_per_hex`] — `sub_57EA80` (дизассемблирован по инструкциям).
//! * [`turn_start_mp`] — сырая формула `sub_5165F0` вместе с зажимом `max(0, value)` из `sub_5C39D0` (проход заполнения — единственное место, где результат `sub_5165F0` наблюдается).
//! * [`spend_mp`] — `sub_518DF0`, ЕДИНСТВЕННЫЙ шов списания: зажим на нуле, вне боя no-op, событие «MP изменились» (Hex-Rays).
//! * [`route_cost`] — ядро `sub_572470`, `0x572636`–`0x572690` (дизассемблер).
//! * [`hex_budget`] — целиком `sub_581A90` (запрос бюджета `StepLimitDrv`): `0` для ПЕРЕГРУЖЕННОГО тела, иначе `MP / mp_per_hex` с округлением вниз, `0`, если не хватает на гекс. Зовущие подают ЖИВОЙ баланс. Боевого гейта НЕТ (в отличие от [`spend_mp`]).
//!
//! # Жизненный цикл MP
//!
//! 0. **Сразу после расстановки уровня** оригинал разом пересчитывает ход ВСЕМ существам: `[ДИЗ 0x50DBC0…0x50DC17]` обход реестра по маске `0x700` (итератор `sub_516550` + `sub_5205F0`/`sub_5206F0`, аргументы `0xFF`, `0x3B0000`),
//!    каждому — `push [edx]` / `call 0x527570` (рассылка сообщения-объекта `0x690D58` через слот `+0x10`). **У порта отдельного шага НЕТ и он не нужен**: `[ВЫВ]` свежая карта несёт полные очки САМА — `current_mp` каждого тела
//!    инициализируется при постройке населения (`crates/kdgame/src/level/scene.rs`, `load_population`: `current_mp: movement.as_ref().map(|movement| movement.turn_start_mp)`). `None` — где порт очков не ведёт (техника `tech.txt`, торговцы, нет `unit_inv.txt`).
//! 1. **Начало хода стороны**: [`turn_start_mp`] ПРИСВАИВАЕТСЯ каждому телу стороны (`sub_51FCC0` через [`super::turn::mp_restore`]); остаток прошлого хода НЕ переносится, пополнение боем не гейтится.
//! 2. **До ПЕРВОГО шага маршрута**: [`hex_budget`] отвечает, потянет ли тело хоть гекс; не потянет — не сдвинется ни на волос (одноразовый блок первого шага `sub_5BB8B0` спрашивает `head->slot2` (StepLimitDrv) ДО списания
//!    и возвращает тело на его гекс при ответе `0`, см. [`super::movement`]).
//! 3. **За каждый вошедший гекс**: [`spend_mp`] снимает `mp_per_hex` (СНИМОК на маршрут), затем [`hex_budget`] решает, потянет ли следующий (`sub_5BBA40`) — ходьба останавливается с `MP mod price`, который НЕ сгорает (остаётся на поворот или `use`).
//! 4. **Максимум нигде не хранится.** HUD оригинала (`sub_56C440`) зовёт `sub_5165F0` заново каждый кадр как знаменатель шкалы MP, так что МАСШТАБ шкалы плывёт с весом рюкзака посреди хода; нужное «из скольких» пересчитывать [`turn_start_mp`], а не кэшировать.
//!
//! [`turn_cost`] и [`stance_change_cost`] — воспроизведения дизассемблированных фактов о повороте и смене позы (отдельного `sub_*` в исходном рекон не было); доказательства — в их доках.
//!
//! # Чего модуль НЕ ведёт намеренно
//!
//! * **Сам баланс**: [`spend_mp`] берёт баланс и возвращает новый; владелец — `crate::level::scene::PopulationPlacement::current_mp`, потик по гексам — [`super::movement::MovingBody`].
//! * **MP на что-либо кроме ходьбы**: поворот ([`turn_cost`]) и `use` (3 MP) в оригинале платные, здесь пока НЕ списываются (нет живого состояния фасинга/взаимодействия); подключение — один вызов [`spend_mp`] по тому же балансу.
//! * **[`Stance`] и [`Gait`] у каждого размещённого тела живые**: поза (`crate::level::scene::PopulationPlacement::stance`, `GraphHuman+48`: `1` присед, `2` стоя) пишется через [`set_stance`], походка (`…::gait`, `GraphHuman+44`) — через [`set_gait`].
//!   Оба пересчитывают [`CharacterMovement::mp_per_hex`] на месте, как `sub_583730`, а смена позы списывает [`stance_change_cost`] через [`spend_mp`]. Снимок при загрузке строится на [`Stance::SimpleStand`] + [`Gait::Walk`]:
//!   так ВЕДЁТ СЕБЯ свежесозданный `GraphHuman` (`sub_545720` пишет `0`/`0`/`2`, все читатели проверяют `== 1`, см. [`Stance`]).
//! * **Бонус силы от имплантов/черт** (поле `+0x54` оригинала): [`turn_start_mp`] берёт `strength_bonus: i32` параметром, а не зашивает `0`; имплантов в порте нет, каждый ВЫЗЫВАЮЩИЙ передаёт `0` на виду (с `TODO(M5.5)` на месте вызова).
//! * **Сам флаг боевого режима `sub_5C3800`**: [`route_cost`]/[`spend_mp`] берут `mp_accounting_enabled: bool` (как параметр `global` у [`super::path::PassField::accessible`]); модуль глобалов не опрашивает.
//!   Что это за флаг — «игрок видит враждебное тело» (Hex-Rays; `crate::level::scene::GameScene::combat_mode` выводит его из [`super::vision`]); имя перевёрнуто: `sub_5C3800` возвращает `true`, когда учёт ВЫКЛЮЧЕН.
//!
//! # Отрицательный факт рекона
//!
//! **`MPLimitDrv` в пользовательском click-to-move не участвует**: набор флагов этого пути (`0x8FBB`) не содержит его бита (`0x4`) — оригинал игрока этим драйвером не гейтит, маршрут обрывает только `StepLimitDrv` ([`hex_budget`]).
//! Для движения ИИ (другой набор флагов) этого предполагать нельзя.
//!
//! # ОТСТУПЛЕНИЕ от `imul`
//!
//! `hexes * mp_per_hex` в [`route_cost`] — `i32::saturating_mul` (счёт гексов `u32` зажимается в `i32::MAX`), а не `imul` оригинала. На достижимых значениях (до 8134 гексов на `cybercenter.grid` × однозначная цена) не наблюдается;
//! враждебный/модовый вход не получит заворачивания `imul`.
//!
//! # API без живого вызывающего
//!
//! [`turn_cost`], [`max_weight`], [`is_overloaded`] верны и протестированы по формулам, но `level::scene` их пока не зовёт (платного поворота ещё нет). Живые потребители: `crate::logic::movement` — [`hex_budget`]/[`spend_mp`]/[`mp_per_hex`],
//! `level::scene` — [`route_cost`]/[`set_gait`]/[`set_stance`]. [`Stance::GuardStand`]: живое поле `GraphHuman+52` есть (`crate::level::scene::PopulationPlacement::alert`), его пишет пересчёт боевой стойки последним шагом загрузки
//! (`crate::level::scene::GameScene::recompute_alert_stances`).

use super::inventory::{self, ContainerContents, ItemInstance};
use super::item_sets::ItemSets;
use super::items::{ItemKind, ItemTables};
use super::people::PeopleTables;
use super::spawn_runtime::PlacedCharacter;
use super::unit_inv::UnitInv;
use crate::model::species::WeaponClass;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Поза движения тела: [`is_crouching`](Stance::is_crouching) — единственное, что читает [`mp_per_hex`]; различие `SimpleStand`/`GuardStand` важно только в [`stance_change_cost`] (переход между ними бесплатен).
///
/// **Почему это ОТДЕЛЬНЫЙ тип от [`crate::model::species::Stance`].** Тот — полный четырёхзначный ключ АНИМАЦИИ (`SimpleStand`, `GuardStand`, `Sit`, `Suit`); модулю нужен один бит «присел ли», у `Suit` (скафандр) нет аналога в формуле стоимости,
/// а `model` уже зависит от `logic` (обратная зависимость дала бы цикл). Связаны без потерь через [`From`] в `model::species`: `SimpleStand`<->`SimpleStand`, `GuardStand`<->`GuardStand`, `Sit`<->`Crouch`, `Suit` -> `SimpleStand`
/// (платит как стоящий: формула читает только двоичный флаг присеста).
///
/// [`Stance::SimpleStand`] — [`Default`], потому что так ВЕДЁТ СЕБЯ `GraphHuman` с конструктора — **не потому, что конструктор пишет `2`**: `sub_545720` пишет `+44 = 0` (походка), `+48 = 0` (тактическая поза), `+52 = 2` (стоячий подрежим)
/// (`0x545763`+, рекон `0x545720`); все читатели `+48` проверяют строго `== 1` (рекон `0x527930`, исчерпывающий обход семи), так что свежее тело «не присело». Единственное место, где `0` не равен `2`, — [`stance_change_cost`];
/// эта причуда не воспроизводится, достижимость — открытый вопрос рекона.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Stance {
    #[default]
    SimpleStand,
    GuardStand,
    Crouch,
}

impl Stance {
    #[must_use]
    pub fn is_crouching(self) -> bool {
        matches!(self, Stance::Crouch)
    }
}

/// Скорость тела — `GraphHuman+44` (рекон `0x545F70`, декомпилировано): `1` бег, `2` ходьба. Пишется только через [`set_gait`] (применяет вето [`can_run`]); читают [`mp_per_hex`], [`super::movement::action_for`] (строка клипа)
/// и `crate::level::scene::PopulationPlacement::run_speed`/`walk_speed`. [`Gait::Walk`] — [`Default`]: покой оригинала — ходьба (`sub_545720` ставит `+44` в `0`, не в `2`, все читатели проверяют `== 1`, так что всё, что не «бег», — ходьба).
/// В отличие от позы, `0` и `2` здесь взаимозаменяемы: смена походки ничего не стоит.
/// Рекон: `0x545F70`, `0x545720` (дизассемблирован).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Gait {
    #[default]
    Walk,
    Run,
}

/// Ячейка `suit` в `armors.txt` для скафандра — ЕДИНСТВЕННОЕ значение, которое отвергает броневая половина [`can_run`].
///
/// **Данные, не дизассемблер.** Оригинал проверяет `armour[+100] == 6` (`sub_53BC40`, из `sub_514A70`); таблица, переводящая шесть написаний колонки `suit` в малые числа, дизассемблером не читалась. `6` приходится на `scuba`,
/// если перечисление 1-базное по порядку первого появления значений в колонке — измерено по `Scripts/Logic/armors.txt`: `norm`, `suit1`, `suit2`, **`suit4`, `suit3`**, `scuba` (порядок НЕ числовой; `scuba` последний при любом).
/// Это вывод по ОДНОЙ опоре (порядок колонки): прежняя вторая опора — «`species/space.txt` единственный вид с настоящим `Suit`-блоком» — опровергнута перемером (18 из 34 матриц стоек содержат одинаково заполненный блок `Suit`, 17 побайтно идентичны;
/// `art_master.txt` отличается лишь хвостовой табуляцией), блок `Suit` о скафандре ничего не говорит. Записано как вывод (рекон `0x514A70`, `status: partial`), не как восстановленная константа.
pub const SCUBA_SUIT: &str = "scuba";

/// Слот [`PlacedCharacter::items`], откуда берётся надетая броня ≙ `slot[+8]`, фильтр `classOf(...) == 16` (`sub_514A70`); соседний с `crate::logic::hold::HANDS_SLOT`.
pub const BODY_SLOT: &str = "body";

/// Броневая половина `sub_514A70`: разрешается ли ячейка [`BODY_SLOT`] в броню, чья колонка `suit` в `armors.txt` равна [`SCUBA_SUIT`].
/// Ячейка — ключ `item_sets.txt` во всех строках данных ([`character_movement`]), раскрывается через [`inventory::fill`], как [`weigh_equipment_cell`], с запасом прямого [`ItemTables`] для рукописного сырого `sys_name`.
/// Решает ПЕРВАЯ найденная броня (как единственное чтение `slot[+8]` в `sub_514A70`); ни одна ячейка `body` в данных не раскрывается больше чем в одну (скафандр — `armor_5` = один вызов `armor (mars_dril_m2)`).
#[must_use]
pub fn wears_scuba(character: &PlacedCharacter, items: &ItemTables, sets: &ItemSets) -> bool {
    character
        .items
        .iter()
        .filter(|(slot, _)| *slot == BODY_SLOT)
        .flat_map(|(_, names)| names)
        .any(|name| worn_armor_suit(name, items, sets) == Some(SCUBA_SUIT))
}

/// Ячейка `suit` первой брони, в которую раскрывается одно имя ячейки снаряжения, или `None` — по-ячеечная половина [`wears_scuba`].
fn worn_armor_suit<'a>(name: &str, items: &'a ItemTables, sets: &ItemSets) -> Option<&'a str> {
    match inventory::fill(name, sets, items) {
        ContainerContents::Filled(instantiated) => instantiated
            .items
            .iter()
            .find_map(|item| match item {
                ItemInstance::Armor(armor) => Some(armor.common.sys_name.as_str()),
                _ => None,
            })
            .and_then(|sys_name| items.armors.get(sys_name))
            .map(|armor| armor.suit.as_str()),
        // Вообще не ключ `item_sets.txt`: сырой `sys_name` из `armors.txt` (в данных 0 ячеек, но рукописное всё равно читаем).
        ContainerContents::UnknownSet(set_name) => {
            items.armors.get(&set_name).map(|armor| armor.suit.as_str())
        }
        ContainerContents::Empty | ContainerContents::UnparsedSet(_) => None,
    }
}

/// `sub_514A70`: может ли тело бежать вообще. `false` заставляет [`set_gait`] выставить [`Gait::Walk`] что бы ни просили.
///
/// ```text
/// canRun(ch):
///   armour = body slot's armour, if any
///   weapon = held item
///   if armour && armour[+100] == 6:  return false   // scuba suit
///   if !weapon:                      return true
///   if weapon[+180] == 5:            return false   // rocket
///   if weapon[+180] == 4:            return false   // autocannon
///   return true
/// ```
///
/// # На чём держится каждый из трёх членов
///
/// **`wears_scuba`** — колонка `suit` в `armors.txt`; дизассемблер доходит до `armour[+100] == 6`, что `6` = `scuba` — вывод (см. [`SCUBA_SUIT`]).
/// **`class`** — `WeaponClass::Autocannon`/`Rocket` порт выводит из ячейки `hold_type` через ПОЛНОСТЬЮ дизассемблированную цепочку `sub_535B70` → `sub_547A50` → `sub_449850` (таблица [`WeaponClass::from_hold_type`]).
/// Не дизассемблирован другой конец: что `weapon[+180] == 4` — autocannon, `== 5` — rocket; это вывод рекона (`0x514A70`, `partial`), подкреплённый ниже.
/// **`run_clip_count`** — сколько клипов разрешает клетка `(stance, class, Run)` тела ([`super::movement::walking_clip_pool`]). В оригинале этого члена НЕТ: он делает ЦЕЛЬ вето явной и подкрепляет вывод выше.
/// Измерено по 35 двуногим `species/*.txt` обоих оверлеев (34 матрицы стоек; 35-й `small_rat.txt` — двустрочная строка формата `vehicle.txt`): из 88 блоков стоек с клипами `Run` —
/// * **61 обнуляют ровно `{Autocannon, Rocket}`** относительно своей строки `Walk` — точно два оружейных случая `sub_514A70`;
/// * 21 не обнуляют ничего (в их `Walk` нет клипов `Autocannon`/`Rocket`: все блоки `Suit`, стоячие блоки `big_rat`/`mortimer`);
/// * 6 расходятся (ниже).
/// Вето нужно, чтобы машину состояний не просили о клипе, которого нет в данных.
///
/// # Шесть блоков, где два правила расходятся
///
/// * `armyuser.txt`, `newarmyuser.txt` (`Simple Stand`, `Guard Stand`) обнуляют и колонку `Cannon` в `Run`; `sub_514A70` `cannon` не вето, оригинал дал бы бежать и искать пустую клетку, порт отказывает. **В данных 0 тел** (по 31 `Scripts/Spawn/*.txt` ни одно из них не несёт cannon-предмет).
/// * `big_rat.txt` заполняет `Autocannon` в `Run` (`Simple Stand`): клип ЕСТЬ, одного счёта клипов хватило бы пустить бежать, а класс держит порт согласным с `sub_514A70`; `police_dept` запись 42 (`bik14`, `white_wolf_normal`) — настоящее тело на этом.
/// * `Guard Stand` у `big_rat.txt` обнуляет только `Rocket`, по той же причине; поза `GuardStand` живая (`crate::level::scene::GameScene::recompute_alert_stances`), случай достижим.
/// * `Sit`-блок `mortimer.txt`: `Run` заполнен ТОЛЬКО под `Grenade` — тест корпуса `mortimer_can_only_run_crouched_with_a_grenade` его фиксирует.
///
/// Тело, чей вид не даёт НИ одного клипа `Run`, порт тоже отвергает, оригинал — нет. Строка `Run` есть во всех матрицах; пусты её КЛЕТКИ: десять файлов с пустой строкой `Simple Stand`/`Run` (`armchair`, `bardrinker`, `laybench`, `layground`, `personnel`, `rg`, `sleeper`,
/// `small_rat`, `stripper`, `stripper3`; `small_rat.txt` вообще не матрица). У остальных девяти пуста и `Walk`: декоративные тела, которые никуда не ходят — расхождение ненаблюдаемо.
///
/// # Измерено по корпусу (`tests/logic_movepoints.rs`)
///
/// Из 735 тел `Section::People` в 31 таблице спавна **682 могут бежать**; 30 отвергнуты за автопушку/ракетницу, 17 — у вида нет клипов `Run`, 6 — скафандр. **Эти 6 отвергнуты дважды**: все скафандровые — `spacemarine`, у `space.txt` нет `Simple Stand` `Run`
/// ни в одной колонке; член скафандра не меняет ни одного вердикта на данных (удаление валит только юнит-тесты модуля, проверено мутацией). Остаётся, потому что `sub_514A70` проверяет его ПЕРВЫМ, а `canCrouch` (`sub_514AF0`) — только этот же тест.
#[must_use]
pub fn can_run(wears_scuba: bool, class: WeaponClass, run_clip_count: usize) -> bool {
    !wears_scuba
        && !matches!(class, WeaponClass::Autocannon | WeaponClass::Rocket)
        && run_clip_count > 0
}

/// Что сделал один вызов [`set_gait`]: `sub_545F70` различает ровно эти случаи, потому что событие `0x17` («походка сменилась») рассылает только НАСТОЯЩАЯ смена.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GaitChange {
    /// Чем походка СТАЛА после вызова, а не что просили.
    pub gait: Gait,
    /// `true`, когда вызов реально сменил её (`v3 != result` в `sub_545F70`). Аналог рассылки `0x17` у порта — инвалидировать пересчитываемое (`mp_per_hex`, оверлей досягаемости); просьба о той же походке не должна стоить волнового обхода.
    pub changed: bool,
    /// `true`, когда запрошен [`Gait::Run`], а [`can_run`] отказал. Оригинал отказывает ПОДМЕНОЙ, не отвержением: `result = 2` (ходьба), поле пишется, вызывающему не сообщается. Флаг нужен только для диагностики порта.
    pub vetoed: bool,
}

/// `sub_545F70` (декомпилировано, рекон `0x545F70`): запросить походку, получить ту, в которой тело окажется.
///
/// ```text
/// setGait(this, gait):
///   v3 = *(this + 44)                                  // the previous gait
///   owner = vslot20(*(this + 32))
///   if (!owner || !canRun(owner)) result = 2           // FORCED walk, not a refusal
///   else                          result = gait
///   *(this + 44) = result
///   if (owner && v3 != result) broadcast(owner, 0x17)  // only a REAL change is announced
/// ```
///
/// **Смена походки бесплатна**: `sub_545F70` MP не трогает, в отличие от парной `sub_545FC0` (смена позы, [`stance_change_cost`], `7` MP). **Вместе с [`set_stance`] это целиком `Switch2Run`**: три кнопки нижней панели —
/// по две записи поля: `Switch2Run` (`sub_5731D0`) `gait = 1, stance = 2`, `Switch2Sit` (`sub_573240`) `gait = 2, stance = 1`, `Switch2Stand` (`sub_5732F0`) `gait = 2, stance = 2`; собирает их
/// `crate::level::scene::GameScene::switch_to_run`/`switch_to_sit`/`switch_to_stand`. Эта функция о позе ничего не знает.
#[must_use]
pub fn set_gait(current: Gait, requested: Gait, can_run: bool) -> GaitChange {
    // `if (!canRun) result = 2 else result = a2` — вето подменяет ходьбой ЧТО БЫ ни просили: запись не пропускается, отказ не сообщается.
    let gait = if can_run { requested } else { Gait::Walk };
    GaitChange {
        gait,
        changed: gait != current,
        vetoed: requested == Gait::Run && !can_run,
    }
}

/// `sub_57EA80`: цена в MP за ОДИН гекс, дизассемблировано по инструкциям. Порядок несущий: присед умножает ПЕРВЫМ, бег делит ВТОРЫМ, и только итог зажимается снизу `1.0` перед усечением:
///
/// ```text
/// cost = (hex_cost_factor2 - dexterity / hex_cost_factor3) * hex_cost_factor1
/// if crouching:   cost *= hex_cost_crouch_factor    // FIRST
/// if running:     cost /= hex_cost_run_factor        // SECOND
/// if cost < 1.0:  cost = 1.0
/// mp_per_hex = (int) cost                            // cvttss2si: TRUNCATION, not rounding
/// ```
///
/// **При данных `hex_cost_crouch_factor` (ровно `2.0`) порядок присед/бег по результату ДОКАЗУЕМО ненаблюдаем**: умножение на точную степень двойки в IEEE 754 без потерь, так что `(cost * 2.0) / run == (cost / run) * 2.0` бит в бит
/// (регрессионно проверено по целым dexterity `0..300`, по построению верно и для остальных).
/// **На произвольные (не степени двойки) коэффициенты это НЕ обобщается**: расхождение реально, но редко — независимый перебор в 2 000 000 выборок нашёл 4 расходящиеся пары (прежний вывод «в 200 000 ни разу» был ожидаемым нулём, не свойством арифметики).
/// Порядок всё равно закодирован буквально по дизассемблеру (присед, затем бег): цель — исходник, совпадающий с кодом. Синтетический `UnitInv`: `hex_cost_order_is_literally_crouch_then_run_for_factors_where_it_is_observable`;
/// как найдена расходящаяся тройка — `tests::derive_a_crouch_run_order_divergence` (`#[ignore]`).
#[must_use]
pub fn mp_per_hex(dexterity: i32, stance: Stance, gait: Gait, unit_inv: &UnitInv) -> i32 {
    let mut cost = (unit_inv.hex_cost_factor2 - dexterity as f32 / unit_inv.hex_cost_factor3)
        * unit_inv.hex_cost_factor1;
    if stance.is_crouching() {
        cost *= unit_inv.hex_cost_crouch_factor;
    }
    if gait == Gait::Run {
        cost /= unit_inv.hex_cost_run_factor;
    }
    if cost < 1.0 {
        cost = 1.0;
    }
    // `as i32` по неотрицательному f32 усекает к нулю, как `cvttss2si`; `cost >= 1.0` благодаря зажиму выше, неоднозначности знака нет.
    cost as i32
}

/// Сырая формула `sub_5165F0` вместе с зажимом `max(0, value)` прохода заполнения `sub_5C39D0` — оригинал показывает это значение только после зажима (MP тела пишет проход заполнения, не читает напрямую из `sub_5165F0`),
/// поэтому незажатого варианта модуль не выставляет.
///
/// ```text
/// mp = (int)((strength + strength_bonus) * mps_for_turn_strength_factor
///            - carried_weight * mps_for_turn_weight_factor)
/// mp = max(0, mp)
/// ```
///
/// `strength_bonus` — вклад имплантов/черт (`+0x54` оригинала); имплантов в порту нет, каждый вызывающий передаёт `0` явно (почему на месте вызова — в доке модуля).
#[must_use]
pub fn turn_start_mp(
    strength: i32,
    strength_bonus: i32,
    carried_weight: f32,
    unit_inv: &UnitInv,
) -> i32 {
    let raw = (strength + strength_bonus) as f32 * unit_inv.mps_for_turn_strength_factor
        - carried_weight * unit_inv.mps_for_turn_weight_factor;
    (raw as i32).max(0)
}

/// `max_weight = (strength + strength_bonus) / max_weight_factor` — предел, с которым [`is_overloaded`] сравнивает.
///
/// **`strength_bonus` здесь отсутствовал, и нашёл это эмуляторный оракул** (`crates/kdgame/oracle/gold/max_weight.tsv`). Доказано дизассемблером: `sub_516B20` читает `[+0x54] + [+0x2C]` до деления —
/// ```text
/// 0x516b2d  mov ecx, [eax + 0x54]      ; the bonus term
/// 0x516b30  add ecx, [eax + 0x2c]      ; the base
/// 0x516b3a  divss xmm0, [0x703ebc]     ; / max_weight_factor
/// ```
/// — та же пара, что суммирует [`turn_start_mp`] (`sub_5165F0`, `0x5165ff`/`0x516602`). Без бонуса тело с имплантом силы получало низкий предел и ЛОЖНУЮ перегрузку, а у перегруженного бюджет шагов нулевой — тело вообще не двигалось.
#[must_use]
pub fn max_weight(strength: i32, strength_bonus: i32, unit_inv: &UnitInv) -> f32 {
    (strength + strength_bonus) as f32 / unit_inv.max_weight_factor
}

/// Превышает ли `carried_weight` [`max_weight`] — первый тест `sub_581A90`, вынесенный предикатом (и аргумент [`hex_budget`], где он решает), чтобы подсказку `weight_overload` можно было показать независимо от числа бюджета.
#[must_use]
pub fn is_overloaded(
    carried_weight: f32,
    strength: i32,
    strength_bonus: i32,
    unit_inv: &UnitInv,
) -> bool {
    carried_weight > max_weight(strength, strength_bonus, unit_inv)
}

/// Бюджет остановки движения `StepLimitDrv` В ГЕКСАХ — вся `sub_581A90` (слот 3 vtable `HumanMoveStrategy` `0x694904`), дизассемблировано:
///
/// ```text
/// if (carriedWeight > maxWeight) return 0;   // an OVERLOADED body does not move at all
/// return sub_5B23E0(stats) / this[+8];       // MP / mp_per_hex, integer divide
/// ```
///
/// **Перегруз — АРГУМЕНТ, а не то, что вызывающему «доверено» свернуть**: прежний контракт («перегруженное тело подаёт `mp = 0`») не соблюдал никто, и перегруженное тело сохраняло полный бюджет. `sub_581A90` проверяет вес сама, на каждый вызов, до MP;
/// [`CharacterMovement::overloaded`] считается рядом с [`CharacterMovement::mp_per_hex`], чтобы быть под рукой.
/// **Боевого гейта нет**: ни `sub_581A90`, ни её вызывающий `sub_5C03E0` не спрашивают `sub_5C3800`, так что бюджет тот же в бою и вне, а тело, не потянувшее гекс, отвергается так и так. Гейтится боем оверлей досягаемости `sub_530530`
/// (`sub_5C3800() || cost <= budget + 1`) — другая функция; см. `crate::level::scene::GameScene::overlay_anchor_budget_hexes`.
/// Парное списание — `sub_518DF0` ([`spend_mp`]).
#[must_use]
pub fn hex_budget(mp: i32, mp_per_hex: i32, overloaded: bool) -> u32 {
    if overloaded || mp <= 0 || mp_per_hex <= 0 {
        return 0;
    }
    (mp / mp_per_hex) as u32
}

/// `sub_518DF0`: снять `cost` MP с ЖИВОГО баланса тела, с зажимом на нуле — ЕДИНСТВЕННЫЙ шов списания порта, единственное место, где очко движения реально тратится.
///
/// ```text
/// sub_518DF0(stats, delta):                    // delta is NEGATIVE (UpdateMPDrv passes -price)
///     if (owner_flags & 0x100000) return;      // not reproduced -- see below
///     if (sub_5C3800() != 0) return;           // out of combat: nothing is deducted at all
///     v5 = 0; if (delta + mp > 0) v5 = delta + mp;
///     mp = v5;                                 // clamped at 0, never negative
///     fire event 0x0A                          // "MP changed" -- the HUD is SUBSCRIBED, not polling
/// ```
///
/// **`mp_accounting_enabled` — боевой режим `sub_5C3800` наоборот** (`sub_5C3800` возвращает `true`, когда учёт ВЫКЛЮЧЕН): `false` = вне боя = функция возвращает баланс как есть.
/// `crate::level::scene::GameScene` выводит его из зрения (поле `combat_mode`); для самого флага — только Hex-Rays (рекон `0x5C3800`, см. параметр того же семейства у [`route_cost`]).
/// **Любой будущий источник MP — один вызов этой функции**, не своя арифметика. Живые вызывающие: пошаговое списание [`super::movement::MovingBody`] (`UpdateMPDrv`, цена — снимок) и поправка НАЧАЛА ХОДА в
/// `GameScene::begin_side_turn` (`sub_530710` шаг 5: ненулевой `person[+0xE8]` забирается из баланса, только что заполненного шагом 1 — `PopulationPlacement::mp_correction`); поворот ([`turn_cost`], 1 MP за 45°) и `use` (3 MP)
/// подключаются вызовом со своей ценой (`tests::spend_mp_takes_any_cost_not_just_a_per_hex_one`).
/// **Не воспроизведено: ранний выход `owner_flags & 0x100000`** (бит флага сущности, проверяемый ДО боевого гейта — тело с ним не платит MP вовсе). Рекон не установил его смысл, слова флагов сущности у порта нет — записано, а не приближено выдуманным предикатом.
#[must_use]
pub fn spend_mp(current_mp: i32, cost: i32, mp_accounting_enabled: bool) -> i32 {
    if !mp_accounting_enabled {
        return current_mp;
    }
    (current_mp - cost).max(0)
}

/// Ядро `sub_572470` (`0x572636`–`0x572690`): ЦЕНА в MP маршрута из `hexes` гексов, либо — когда тело не по карману и учёт включён — ОТРИЦАТЕЛЬНАЯ НЕХВАТКА, которую оригинал подставляет вместо цены до показа игроку
/// («красное число, которое видит игрок, — это нехватка, а не цена»).
///
/// ```text
/// if overloaded: price is 0, the move is refused regardless (weight_overload hint)
/// hexes = wave-search distance to the target (caller's job, not this function's)
/// cost = hexes * mp_per_hex                     // integer multiply
/// if cost > current_mp and accounting is on:
///     cost = current_mp - cost                  // NEGATIVE = shortfall
/// ```
///
/// Повороты по пути и смены позы в `hexes`/эту формулу намеренно НЕ входят — [`turn_cost`]/[`stance_change_cost`].
/// **`0` неоднозначен: «перегружен» и «настоящий нулевой маршрут»** — различать должен вызывающий (`overloaded` или `hexes == 0`); [`is_overloaded`] уже есть, и у каждого вызывающего ([`GameScene::cursor_route_cost`](crate::level::scene::GameScene::cursor_route_cost)) он под рукой.
#[must_use]
pub fn route_cost(
    hexes: u32,
    mp_per_hex: i32,
    current_mp: i32,
    mp_accounting_enabled: bool,
    overloaded: bool,
) -> i32 {
    if overloaded {
        return 0;
    }
    let hexes = i32::try_from(hexes).unwrap_or(i32::MAX);
    let cost = hexes.saturating_mul(mp_per_hex);
    if mp_accounting_enabled && cost > current_mp {
        return current_mp - cost;
    }
    cost
}

/// `sub_527830`: ЦЕНА в MP поворота лицом к `to_angle` от `from_angle` (радианы), шаг на 1 MP — [`UnitInv::turn_threshold_radians`].
///
/// ```text
/// delta = fmod(|from_angle - to_angle|, 2*pi)
/// if delta > pi: delta = 2*pi - delta            // shorter side of the circle
/// cost = ceil(delta / turn_threshold_radians)
/// ```
///
/// # ДОКАЗАНО ДИЗАССЕМБЛЕРОМ
///
/// `sub_527830` (`0x527830..0x5278C4`, дизассемблирована целиком) — эта формула инструкция в инструкцию и ЕДИНСТВЕННЫЙ производитель цены поворота: `sub_5AE170` («повернуться к углу») зовёт её и отдаёт ответ в `sub_5ADFC0`,
/// который снимком кладёт в `RotateActivity+0x2C` (дальше — `crate::level::scene::GameScene::advance_active_rotation`).
///
/// ```text
/// 0x00527840  call 0x5466c0                 ; the body's CURRENT heading, returned in st0
/// 0x0052784d  subss xmm0, [ebp + 0xc]       ; cur - target
/// 0x00527852  andps xmm0, [0x682c10]        ; fabs   (mask ffffff7f x4)
/// 0x00527859  cvtss2sd xmm0, xmm0           ; WIDEN to double for the CRT call
/// 0x0052786b  call 0x63fd54                 ; fmod(|d|, [0x6849f8] = 6.2831854820251465, double)
/// 0x00527878  cvtpd2ps xmm1, xmm1           ; narrow back to f32
/// 0x0052787c  comiss xmm1, [0x684a00]       ; > pi ?          ([0x684a00] = 3.1415927f)
/// 0x00527885  movss  xmm0, [0x684a04]       ;   d = 2pi - d   ([0x684a04] = 6.2831855f)
/// 0x00527894  divss  xmm1, [0x703f64]       ; / threshold     ([0x703f64] = 1.5707962f)
/// 0x0052789f  cvtps2pd xmm0, xmm1           ; WIDEN again
/// 0x005278a7  call [0x6812b8]               ; ceil, in double
/// 0x005278b5  cvtpd2ps xmm0, xmm0           ; narrow back to f32
/// 0x005278bc  cvttss2si eax, xmm0           ; (int)
/// ```
///
/// Все четыре константы прочитаны БАЙТАМИ из образа, не из Hex-Rays (он дважды врал о константах с плавающей точкой). `0x703F64` держит встроенное `0x3FC90FDA` — на один ULP НИЖЕ `f32` `pi/2` (`0x3FC90FDB`),
/// «умолчание `pi/2`» верно лишь на глаз; `unit_inv.txt` кампании перезаписывает его [`UnitInv::turn_threshold_radians`] = `pi/4` (`0x3F490FDB`, этот точен).
/// **Оба вызова CRT идут в DOUBLE с сужением до `f32`, но обычная `f32`-арифметика порта совпадает на всех точках эталонной таблицы**: `fmod` точен, а `ceil` от `f32` — целое, переживающее круг.
///
/// # ДОКАЗАНО ИСПОЛНЕНИЕМ (`oracle/gold/turn_cost.tsv`, 1248 точек)
///
/// `tools/gen_gold_movepoints.py` гоняет байты `0x527848..0x5278C0` в эмуляторе (`tools/emu_oracle.py`) по 8 курсам × 26 целям × 6 значениям `turn_angle_for_1mp`, `tests/oracle_m5_movepoints.rs` сверяет бит в бит.
/// Столбец порога получен ИСПОЛНЕНИЕМ плиты парсера `0x5313B8` (`mulss` на `0x3C0EFA35` = `f32(pi/360)`). Два ведущих вызова пропущены («текущий курс тела»), `fmod`/`ceil` CRT подставлены буквально.
///
/// Два известных расхождения:
/// 1. возвращается `u32`, у оригинала знаковый `int` (`cvttss2si`); `ceil` неотрицательного неотрицателен, на всех входах формулы совпадают;
/// 2. **`turn_angle_for_1mp = 0` оригинал оценивает каждый поворот в [`i32::MIN`], порт — в `0`**: охраны нет, `divss` на ноль, `cvttss2si` даёт «целое неопределённое» `0x80000000`; `as u32` в Rust насыщается и воспроизвести не может,
///    в данных `90.0` — ранний возврат ниже остаётся (`oracle_m5_movepoints::the_zero_threshold_is_the_ports_single_knowing_divergence`).
/// При `turn_angle_for_1mp = 90.0` (порог `pi/4`, 45°) максимальный разворот за вызов (`delta == pi`, 180°) стоит ровно `4` MP (как «Максимум на разворот 180° — 4 MP» исходного рекона), полный оборот — `8` MP за два вызова по 180°
/// (`tests::a_full_circle_costs_eight_mp_across_two_half_turns`), а не от одного вызова с `delta == 2*pi` (по свёртке это `delta == 0`, стоимость `0`).
#[must_use]
pub fn turn_cost(from_angle: f32, to_angle: f32, unit_inv: &UnitInv) -> u32 {
    let threshold = unit_inv.turn_threshold_radians();
    if threshold <= 0.0 {
        return 0;
    }
    let two_pi = std::f32::consts::TAU;
    let mut delta = (from_angle - to_angle).abs() % two_pi;
    if delta > std::f32::consts::PI {
        delta = two_pi - delta;
    }
    (delta / threshold).ceil() as u32
}

/// Гейт `mps_for_pose_change` из `sub_545FC0`: `Simple Stand <-> Guard Stand` бесплатно (оба «стоят», [`Stance::is_crouching`] для обоих `false`); платит только переход через линию стоя/присед —
/// [`UnitInv::mps_for_pose_change`](super::unit_inv::UnitInv::mps_for_pose_change) (`7` в данных).
///
/// ```text
/// if (v8 == 1 && v9 == 2 || v8 == 2 && v9 == 1) {   // the REAL 1<->2 flip, nothing else
///     v16 = -dword_703EA4;                          // mps_for_pose_change = 7
///     sub_518DF0(mp, v16);                          // spend_mp
/// }
/// ```
///
/// # ОТКРЫТО: первый переворот позы оригинала, возможно, бесплатен, а порт всегда его списывает
///
/// `sub_545720` создаёт объект режима с `+48 = 0`, не `2` ([`Stance`], дизассемблировано). Тест `(new == 1 && old == 2) || (new == 2 && old == 1)` при `old == 0` не выполнен, так что ПЕРВЫЙ присед тела,
/// у которого `+48` ещё конструкторский `0`, оригиналу ничего не стоит (поле пишется, событие `0x18` летит, `sub_518DF0` не зовётся). У порта состояния `0` нет ([`Stance`] — три значения), первый переворот списывается как любой.
/// **Не исправлено, потому что достижимость не установлена**: доходит ли живое тело до кнопки приседа с `+48 == 0`, зависит от того, перезаписывает ли его что-то в `2` при спавне (кандидаты `sub_547770`, `sub_4463A0`, `sub_633AB0` — не прослежены;
/// рекон `0x545720`, `UNRESOLVED`). Выдумывать четвёртую позу «ещё не позировал» ради возможно недостижимой скидки в 7 MP — большая выдумка, чем скидка; записано в `oracle/KNOWN_DIVERGENCES.md`.
#[must_use]
pub fn stance_change_cost(from: Stance, to: Stance, unit_inv: &UnitInv) -> i32 {
    if from.is_crouching() == to.is_crouching() {
        0
    } else {
        unit_inv.mps_for_pose_change
    }
}

/// `sub_514AF0` (`canCrouch`): может ли тело вообще присесть. **Вся функция — ПЕРВЫЙ тест [`can_run`] и ничего больше**: проверка скафандра без двух оружейных членов и без портового члена счёта клипов (рекон `0x514A70`: «Близнец `sub_514AF0` = `canCrouch()`, только проверка скафандра»).
/// Отдельная функция, а не вызов [`can_run`] с заглушками: два вето — РАЗНЫЕ наборы тестов, их нельзя принять за один предикат с флагом.
/// **Члена «есть клип `Sit`» здесь НЕТ** (в отличие от `run_clip_count` у [`can_run`]): блок `Sit` пуст у целых видов, которые тактически приседают нормально (`civilian.txt` — весь блок пуст); поза оценивается и списывается, есть для неё анимация или нет
/// (оригинал берёт 7 MP через `sub_545FC0` без поиска клипа). Ответ порта на пустой `Sit` — запасной РЕНДЕР (`crate::level::scene::StancePools`), а не вето.
#[must_use]
pub fn can_crouch(wears_scuba: bool) -> bool {
    !wears_scuba
}

/// Почему [`set_stance`] отказал в запрошенной позе; `None` в [`StanceChange::refused`] — запрошена поза, в которой тело уже.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StanceRefusal {
    /// Случай `sub_527F40`: `if (mp >= dword_703EA4) return 1; if (a2) *a2 = 3; return 0;` — тело не может оплатить [`stance_change_cost`], ничего не происходит, вызывающему отдаётся код [`StanceRefusal::REASON_NOT_ENOUGH_MP`].
    /// **Код `3` — СООБЩЕНИЕ, а не серая кнопка**: единственный вызывающий `sub_527F40` — `sub_561630`, при `0` отдаёт код в `sub_52F380` (случай `3` → строка `aiu_no_mps`) и показывает `sub_56E350`: игрок жмёт живую кнопку и слышит «не хватает очков движения».
    /// Кнопки гасит `sub_571D00`: `sub_464830(v3, 1, sub_514AF0(...))` для `game.button.sit` и `sub_464830(v3, 0, sub_514A70(...))` для `game.button.run` — ПРЕДИКАТЫ `canCrouch`/`canRun` ([`can_crouch`]/[`can_run`]), баланса не смотрят
    /// (прежнее «код `3` гасит кнопку» неверно, рекон `0x573240`).
    NotEnoughMovePoints,
    /// [`can_crouch`] сказал «нет» — тело в скафандре. Оригинал выражает это состоянием `enabled` кнопки `game.button.sit` (`sub_571D00`), а не кодом отказа, так что номера оригинала у этого случая нет.
    SuitForbidsCrouching,
}

impl StanceRefusal {
    /// `*a2 = 3` из `sub_527F40`.
    pub const REASON_NOT_ENOUGH_MP: i32 = 3;

    /// Числовой код отказа оригинала, где он есть.
    #[must_use]
    pub fn reason_code(self) -> Option<i32> {
        match self {
            StanceRefusal::NotEnoughMovePoints => Some(Self::REASON_NOT_ENOUGH_MP),
            StanceRefusal::SuitForbidsCrouching => None,
        }
    }
}

/// Что сделал один вызов [`set_stance`] — брат [`GaitChange`] с двумя вещами, которых у смены походки нет: ЦЕНОЙ и возможностью отказа.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StanceChange {
    /// Чем поза СТАЛА после вызова, а не что просили.
    pub stance: Stance,
    /// `true`, когда вызов реально сменил позу (`if (*(this+12) != v9)` в `sub_545FC0` — тест рассылки события `0x18`). Аналог у порта — инвалидация пересчитываемого (`mp_per_hex`, оверлей досягаемости, пулы клипов);
    /// просьба о той же позе не должна стоить волнового обхода. Запрос `Simple Stand -> Guard Stand` ВЫСТАВИТ флаг (поле меняется) при цене `0` — см. [`Self::cost`].
    pub changed: bool,
    /// Что списал [`stance_change_cost`]: `7` в данных за настоящий переворот стоя<->присед, `0` за всё прочее, включая отказ. Списывает ВЫЗЫВАЮЩИЙ через [`spend_mp`] — баланса у модуля нет.
    pub cost: i32,
    /// Почему ничего не произошло. `Some(_)` означает `changed == false` и `cost == 0`.
    pub refused: Option<StanceRefusal>,
}

/// `sub_545FC0` (декомпилировано, рекон `0x545FC0`) с предпроверкой `sub_527F40` впереди: запросить позу, получить ту, в которой тело окажется, и что оно за неё должно.
///
/// ```text
/// // sub_527F40, the gate the BUTTON HANDLER runs before either field write (sub_561630 wraps it
/// // and shows `aiu_no_mps` on a refusal -- `StanceRefusal::NotEnoughMovePoints`'s own doc):
/// if (mp >= dword_703EA4) return 1;                 // dword_703EA4 = mps_for_pose_change = 7
/// if (a2) *a2 = 3;                                  // refusal code 3, shown to the player
/// return 0;
///
/// // sub_545FC0(modeObj, a2), the setter itself:
/// if (a2 == 1) { if (sub_514AF0(body)) { *(this+12) = 1; sub_449800(body, 4); } }  // crouch: row Sit
/// else if (a2 == 2) { *(this+12) = 2; sub_449800(body, (*(this+13) != 2) + 1); }  // stand up
/// ...
/// if (v8 == 1 && v9 == 2 || v8 == 2 && v9 == 1) {   // a REAL 1<->2 flip
///     v16 = -dword_703EA4;
///     sub_518DF0(mp, v16);                          // 7 MP, immediately
/// }
/// if (*(this+12) != v9) sub_518BA0(entity, 0x18, 0);   // "the pose changed" event
/// ```
///
/// # Четыре факта в форме функции
///
/// **Цена берётся за ПЕРЕВОРОТ, а не за запись.** `Simple Stand <-> Guard Stand` пишет строку матрицы анимации и бесплатно: тест списания `sub_545FC0` — буквально `1<->2` по ТАКТИЧЕСКОМУ полю (`+48`), общему для обоих стоячих подрежимов ([`stance_change_cost`]).
/// **Отказ — отказ, а не подмена.** Противоположность [`set_gait`] (там `sub_545F70` пишет `2` поверх запрошенного молча): здесь поле просто не пишется, `sub_527F40` отдаёт код ([`StanceRefusal::REASON_NOT_ENOUGH_MP`]).
/// **Гейт MP ПЕРВЫЙ, вето скафандра ВТОРОЕ — порядок важен для кода причины.** `sub_527F40` идёт в обработчике кнопки до записи полей; `sub_514AF0` (скафандр) — ВНУТРИ ветки `a2 == 1` `sub_545FC0`, и достигается, лишь когда баланс прошёл.
/// Тело в скафандре и при этом бедное оригинал отказывает кодом `3` (`aiu_no_mps`), а не молча скафандром; функция упорядочена так же (прежняя версия проверяла скафандр первым и выдавала другую причину).
/// **Предпроверка боем НЕ гейтится, намеренно.** `sub_527F40` сравнивает сырой баланс с `7` без `sub_5C3800`: тело, неспособное платить, не меняет позу и вне боя, где [`spend_mp`] ничего бы не списал. Воспроизведено, а не «исправлено»:
/// вне боя балансы порта стоят на [`turn_start_mp`], так что кусается только тел с MP хода меньше `7` (перегруженные, очень слабые) — ровно тем, кому отказывает и оригинал; в бою — и всем потратившим себя ниже `7`.
/// **Анимации перехода нет**: `sub_449800` меняет строку матрицы и зовёт `vtable+116(this, rand(), a3, 0.5f)` — полусекундное перекрёстное затухание; 7 MP уходят мгновенно, тело в новой позе мгновенно.
///
/// `requested` равна ТЕКУЩЕЙ позе — `changed: false, cost: 0, refused: None`, не отказ. `current_mp` — [`Option`]: баланс есть не у каждого тела, которое можно позировать (`None` — техника, торговцы,
/// `crate::level::scene::PopulationPlacement::current_mp`), и тогда гейт ПРОПУСКАЕТСЯ, а не читается как баланс `0` (чтение как ноль отказывало всем таким телам, пока [`set_gait`] писал поле — асимметрия, которой у оригинала нет:
/// `sub_527F40` читает настоящий баланс у каждой сущности). Такому телу ничего и не списывается.
#[must_use]
pub fn set_stance(
    current: Stance,
    requested: Stance,
    current_mp: Option<i32>,
    can_crouch: bool,
    unit_inv: &UnitInv,
) -> StanceChange {
    let unchanged = |refused| StanceChange {
        stance: current,
        changed: false,
        cost: 0,
        refused,
    };
    if requested == current {
        return unchanged(None);
    }
    let cost = stance_change_cost(current, requested, unit_inv);
    // `sub_527F40`, зовётся вызывающим ДО входа в `sub_545FC0`. Гейту есть что сказать только об изменении, которое чего-то стоит; `Simple Stand <-> Guard Stand` бесплатно и перед ним не ставится.
    if cost > 0 && current_mp.is_some_and(|mp| mp < cost) {
        return unchanged(Some(StanceRefusal::NotEnoughMovePoints));
    }
    // `sub_514AF0` внутри ветки приседа `sub_545FC0` — достигается, только когда гейт выше прошёл.
    if requested.is_crouching() && !can_crouch {
        return unchanged(Some(StanceRefusal::SuitForbidsCrouching));
    }
    StanceChange {
        stance: requested,
        changed: true,
        cost,
        refused: None,
    }
}

/// Факты движения [`PlacedCharacter`], посчитанные один раз (см. [`character_movement`]): снимок при загрузке, а не живой баланс. `Serialize`/`Deserialize` — снимок формул движения едет в сейве внутри тела.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterMovement {
    pub dexterity: i32,
    pub strength: i32,
    /// Сумма `weight` всех носимых предметов, которые порт смог разрешить (чего в ней нет — [`Self::unweighed_items`]).
    pub carried_weight: f32,
    pub max_weight: f32,
    pub overloaded: bool,
    pub turn_start_mp: i32,
    pub mp_per_hex: i32,
    /// Диагностика частей [`PlacedCharacter::items`], которым порт не смог приписать `weight`, формата `"<call>(<name>)"` (`"ammo(du_shell)"`, `"key(old_key)"`, `"money(500)"`); [`Self::carried_weight`] их НЕ включает —
    /// сообщается, а не молча считается невесомым.
    pub unweighed_items: Vec<String>,
}

/// Мост [`PlacedCharacter`] (размещённое тело) → [`CharacterMovement`] (факты движения): статы из `people.txt` ([`PeopleTables::people`]), вес из пяти таблиц предметов ([`ItemTables`]) ЧЕРЕЗ [`super::inventory::fill`].
/// Напрямую через [`ItemTables::kind_of`](super::items::ItemTables::kind_of) нельзя: прежняя версия молча теряла большую часть носимого веса.
///
/// # `PlacedCharacter::items` — ключи `item_sets.txt`, а не голые `sys_name`
///
/// Ячейка снаряжения `Scripts/Spawn/<level>.txt` (`hands`, `body`, `backpack`, …) называет не предмет, а СТРОКУ `item_sets.txt`, чья колонка `content` — целый [`super::things::ThingScript`], раскрывающийся в несколько предметов,
/// ни один из которых не назван по набору (`armor_2` → `armor(some_armor_sys_name)`; `eagle6_normal` → `weapon(eagle6, standart_police_shell, 7)`). Измерено: **100% из 3166 ячеек снаряжения — ключи `item_sets.txt`**;
/// прежняя версия, гонявшая [`ItemTables::kind_of`] по ИМЕНИ ЯЧЕЙКИ без раскрытия, оставляла **1562 (49%) невзвешенными** (имя набора никогда не строка `weapons.txt`/`armors.txt`).
/// [`super::inventory::fill`] — готовая проверенная машина раскрытия; функция идёт через неё для каждого имени и падает на прямой [`ItemTables::kind_of`] ТОЛЬКО когда имя не ключ `item_sets.txt`
/// (в данных 0 таких, но рукописный/модовый сырой `sys_name` получит хоть какой-то вес).
///
/// # Что остаётся в [`CharacterMovement::unweighed_items`] после раскрытия
///
/// * `"ammo(<sys_name>)"` — [`ItemInstance::Ammo`]: в `ammunition.txt` нет колонки `weight`;
/// * `"key(<name>)"` — [`ItemInstance::Key`]: ключ/пропуск двери, таблицы нет;
/// * `"money(<amount or empty>)"` — [`ItemInstance::Money`]: наличные не физический объект;
/// * `"info(<category>,<key>)"` — [`ItemInstance::Info`]: запись энциклопедии из скрипта набора; в данных не встречается (защитная категория вместо `unreachable!()`);
/// * `"<call>(<name>)"` — [`super::inventory::UnresolvedItem`]: скрипт набора назвал предмет, которого нет ни в одной таблице (две ошибки авторов `weapon(henric_specialist, ...)`/`weapon(hustav44, ...)` из `logic::item_sets`);
/// * `"unknown_set(<name>)"` / `"unparsed_set(<name>)"` — имя ячейки не строка `item_sets.txt` либо одна из двух строк, которые не разбирает САМ оригинал (`set_body`/`set_knee_left`); в `Scripts/Spawn/*.txt` не встречаются (принадлежат стартовому набору игрока).
///
/// Оружие с патронами считает вес САМОГО оружия ([`ItemInstance::Weapon`]`.weapon.weight`); без веса только число/тип патронов.
/// `None`, когда `character.person` не разрешается в `people.people` — единственных людей, к которым применимы формулы `unit_inv.txt`. У `tech.txt` (`Section::Vehicles`) свой столбец `movepoints` (`TechInfo::movepoints`) — другая система,
/// и имя техники здесь не разрешается: функция структурно возвращает `None`, а не применяет к машине формулу человека.
/// `stance`/`gait` — значения, на которых считается СНИМОК, а не живое состояние: все вызывающие передают [`Stance::SimpleStand`] + [`Gait::Walk`]. Поза и походка потом меняются, и единственное зависящее поле
/// [`CharacterMovement::mp_per_hex`] пересчитывается через [`mp_per_hex`] в момент (`GameScene::set_gait`/`set_stance`, как `sub_583730`), а не повторным вызовом всей функции. `strength_bonus` — тоже переданный вызывающим `0`
/// (см. [`turn_start_mp`]).
/// Поза и походка свежего тела — то, что пишет `sub_545720`.
#[must_use]
#[allow(clippy::too_many_arguments)] // one table/reference per real input this function needs;
                                     // Группировка в структуру лишь переносит счёт аргументов, а не уменьшает его.
pub fn character_movement(
    character: &PlacedCharacter,
    people: &PeopleTables,
    items: &ItemTables,
    sets: &ItemSets,
    unit_inv: &UnitInv,
    stance: Stance,
    gait: Gait,
    strength_bonus: i32,
) -> Option<CharacterMovement> {
    let person = people.people.get(&character.person)?;

    let mut carried_weight = 0.0f32;
    let mut unweighed_items = Vec::new();
    for (_, names) in &character.items {
        for name in names {
            weigh_equipment_cell(name, items, sets, &mut carried_weight, &mut unweighed_items);
        }
    }

    let overloaded = is_overloaded(carried_weight, person.strength, strength_bonus, unit_inv);
    Some(CharacterMovement {
        dexterity: person.dexterity,
        strength: person.strength,
        carried_weight,
        max_weight: max_weight(person.strength, strength_bonus, unit_inv),
        overloaded,
        turn_start_mp: turn_start_mp(person.strength, strength_bonus, carried_weight, unit_inv),
        mp_per_hex: mp_per_hex(person.dexterity, stance, gait, unit_inv),
        unweighed_items,
    })
}

/// M9: цена гекса для ТЕХНИКИ — конструктор `StrategyDetail::VehicleMoveStrategy` (`sub_57F2C0`), целиком:
///
/// ```text
/// *(this + 1) = 4 - sub_4714C0(sub_5B23E0(entity)) / 25;   // integer divide
/// if ( *(this + 1) <= 0 ) *(this + 1) = 1;                  // clamped at ONE, not zero
/// ```
///
/// Числа — ЛИТЕРАЛЫ в коде, не факторы `helper.txt`: техника `hex_cost_factor1/2/3` не читает вообще, поэтому отдельная функция, а не аргумент [`mp_per_hex`]. При данных человек платит `(1.2 - dex/100) * 10`,
/// при том же dexterity техника заметно дешевле за гекс — это движка, не выбор порта.
/// ⚠️ **`dexterity` — рассуждённое чтение, не доказанное**: дизассемблер читает поле `+100` блока параметров сущности (`sub_4714C0` = `return *(this + 25)`), какая колонка `tech.txt` в нём, не установлено
/// (тринадцать посторонних вызывающих читают тот же геттер). `dexterity` — единственная колонка `tech.txt`, чей диапазон в данных (40..70) даёт вменяемые цены, и тот же стат делит формула человека. Что зависит от точности — перечитывать поле.
#[must_use]
pub fn vehicle_mp_per_hex(dexterity: i32) -> i32 {
    (4 - dexterity / 25).max(1)
}

/// Факты движения техники — аналог [`character_movement`] по `tech.txt`. **MP техники — КОНСТАНТА из таблицы** (колонка `movepoints`), не формула: нет силы, веса, перегруза;
/// бюджет `VehicleMoveStrategy` (`sub_581B00`) — целиком `MP / цена гекса`, у человека (`sub_581A90`) ещё ноль для перегруза и масштаб по позе и походке; сюда они не доходят.
/// `None` для `sys_name`, которого нет в `tech.txt` — зеркало поиска по `people.txt` у [`character_movement`], так что вызывающий пробует одно и затем другое.
#[must_use]
pub fn vehicle_movement(sys_name: &str, people: &PeopleTables) -> Option<CharacterMovement> {
    let tech = people.tech.get(sys_name)?;
    Some(CharacterMovement {
        dexterity: tech.dexterity,
        // В `tech.txt` нет колонки силы, и путь техники её не читает.
        strength: 0,
        carried_weight: 0.0,
        max_weight: 0.0,
        // Веса нет — перегружаться нечему (в `sub_581B00` такого теста нет).
        overloaded: false,
        turn_start_mp: tech.movepoints,
        mp_per_hex: vehicle_mp_per_hex(tech.dexterity),
        unweighed_items: Vec::new(),
    })
}

/// Раскрыть ОДНО имя ячейки снаряжения (ключ `item_sets.txt`, см. [`character_movement`]) в предметы через [`inventory::fill`]: `weight` каждого — в `carried_weight`, остальное — диагностикой в `unweighed_items`.
/// Запас — прямой [`ItemTables::kind_of`], только когда `name` не ключ набора (сырой `sys_name`). `pub` ради ЖИВОГО пересчёта веса: снаряжение меняется после загрузки (подбор, торговля, перетаскивание),
/// а таблицы предметов сцены живут весь уровень ([`CharacterMovement`], устаревший снимок).
pub fn weigh_equipment_cell(
    name: &str,
    items: &ItemTables,
    sets: &ItemSets,
    carried_weight: &mut f32,
    unweighed_items: &mut Vec<String>,
) {
    match inventory::fill(name, sets, items) {
        ContainerContents::Filled(instantiated) => {
            for item in &instantiated.items {
                match item {
                    ItemInstance::Weapon { weapon, .. } => *carried_weight += weapon.weight,
                    ItemInstance::Armor(armor) => *carried_weight += armor.weight,
                    ItemInstance::Grenade(grenade) => *carried_weight += grenade.weight,
                    ItemInstance::Implant(equipment)
                    | ItemInstance::Camera(equipment)
                    | ItemInstance::Shield(equipment)
                    | ItemInstance::Scanner(equipment) => *carried_weight += equipment.weight,
                    ItemInstance::Medikit { equipment, .. } => *carried_weight += equipment.weight,
                    // В `ammunition.txt` нет колонки `weight` — невзвешиваемо при любом разрешении.
                    ItemInstance::Ammo { ammo, .. } => {
                        unweighed_items.push(format!("ammo({})", ammo.common.sys_name));
                    }
                    ItemInstance::Key(key_name) => {
                        unweighed_items.push(format!("key({key_name})"));
                    }
                    ItemInstance::Money(amount) => {
                        let amount = amount.map_or_else(String::new, |value| value.to_string());
                        unweighed_items.push(format!("money({amount})"));
                    }
                    ItemInstance::Info { category, key } => {
                        unweighed_items.push(format!("info({category:?},{key})"));
                    }
                }
            }
            for unresolved in &instantiated.unresolved {
                unweighed_items.push(format!("{}({})", unresolved.call, unresolved.name));
            }
        }
        ContainerContents::Empty => {
            // Достижимо только для пустого `name` (цикл по слотам `character.items` его не передаёт — пустой слот раскрывается в пустой `Vec`); оставлено вместо `unreachable!()`, раз сигнатура вызывающему не запрещает.
        }
        ContainerContents::UnknownSet(set_name) => {
            // Не ключ `item_sets.txt` — запасной прямой поиск, чтобы рукописный/модовый сырой `sys_name` получил вес (в данных 0 ячеек).
            match items.kind_of(&set_name) {
                Some(ItemKind::Weapon) => {
                    *carried_weight += items
                        .weapons
                        .get(&set_name)
                        .map_or(0.0, |weapon| weapon.weight);
                }
                Some(ItemKind::Armor) => {
                    *carried_weight += items
                        .armors
                        .get(&set_name)
                        .map_or(0.0, |armor| armor.weight);
                }
                Some(ItemKind::Equipment) => {
                    *carried_weight += items
                        .equipment
                        .get(&set_name)
                        .map_or(0.0, |equipment| equipment.weight);
                }
                Some(ItemKind::Grenade) => {
                    *carried_weight += items
                        .grenades
                        .get(&set_name)
                        .map_or(0.0, |grenade| grenade.weight);
                }
                Some(ItemKind::Ammo) | None => {
                    unweighed_items.push(format!("unknown_set({set_name})"));
                }
            }
        }
        ContainerContents::UnparsedSet(set_name) => {
            unweighed_items.push(format!("unparsed_set({set_name})"));
        }
    }
}
