//! Арифметика очков движения (MP): цена гекса, очки на начало хода, стоимость маршрута, поворота и
//! смены позы.
//! Чистая логика: тело по пути водит [`super::movement`], баланс ОДИН на тело (живой `i32`, как
//! `stats[+0x0C]`) хранит `PopulationPlacement::current_mp`. Формулы берутся из
//! [`super::unit_inv::UnitInv`], не зашиваются.
//!
//! # Что воспроизводит модуль
//! * [`mp_per_hex`] — `sub_57EA80`; [`turn_start_mp`] — `sub_5165F0` с зажимом `max(0, value)` из
//!   `sub_5C39D0`; [`spend_mp`] — `sub_518DF0`, единственный шов списания (зажим на нуле, вне боя
//!   no-op, событие «MP изменились»); [`route_cost`] — ядро `sub_572470`, `0x572636`–`0x572690`;
//!   [`hex_budget`] — вся `sub_581A90` (`StepLimitDrv`: `0` для ПЕРЕГРУЖЕННОГО, иначе `MP /
//!   mp_per_hex` вниз), боевого гейта нет.
//! * [`turn_cost`] и [`stance_change_cost`] — дизассемблированные факты о повороте и смене позы
//!   (своего `sub_*` в рекон не было); доказательства в их доках.
//!
//! # Жизненный цикл MP
//! 0. **После расстановки уровня** оригинал пересчитывает ход всем существам (`[ДИЗ
//!    0x50DBC0…0x50DC17]`, маска `0x700`, `sub_516550` + `sub_5205F0`/`sub_5206F0`, `0xFF`,
//!    `0x3B0000`, `call 0x527570`). У порта шага НЕТ и он не нужен: `[ВЫВ]` `current_mp`
//!    инициализируется при постройке населения (`level::scene`, `load_population`); `None` — где
//!    порт очков не ведёт (техника, торговцы, нет `unit_inv.txt`).
//! 1. **Начало хода стороны**: [`turn_start_mp`] ПРИСВАИВАЕТСЯ каждому телу
//!    ([`super::turn::mp_restore`], `sub_51FCC0`); остаток прошлого хода не переносится, боем не
//!    гейтится.
//! 2. **До первого шага**: [`hex_budget`] отвечает, потянет ли тело хоть гекс; нет — не сдвинется
//!    (`sub_5BB8B0` спрашивает `head->slot2` ДО списания, [`super::movement`]).
//! 3. **За каждый вошедший гекс**: [`spend_mp`] снимает `mp_per_hex` (снимок на маршрут), затем
//!    [`hex_budget`] решает про следующий (`sub_5BBA40`); остаток `MP mod price` не сгорает (на
//!    поворот или `use`).
//! 4. **Максимум нигде не хранится**: HUD (`sub_56C440`) зовёт `sub_5165F0` каждый кадр как
//!    знаменатель шкалы, поэтому масштаб плывёт с весом рюкзака; «из скольких» пересчитывать
//!    [`turn_start_mp`], а не кэшировать.
//!
//! # Чего модуль намеренно не ведёт
//! * **Сам баланс** (`PopulationPlacement::current_mp`; потик по гексам — [`super::movement::MovingBody`]).
//! * **MP на поворот ([`turn_cost`]) и `use` (3 MP)**: в оригинале платные, здесь пока не
//!   списываются (нет живого состояния фасинга/взаимодействия); подключение — один вызов
//!   [`spend_mp`].
//! * **[`Stance`] и [`Gait`]** живые у каждого тела (`stance` — `GraphHuman+48`, `gait` — `+44`),
//!   пишутся [`set_stance`]/[`set_gait`], пересчитывают [`CharacterMovement::mp_per_hex`] на месте,
//!   как `sub_583730`; смена позы списывает [`stance_change_cost`]. Снимок строится на
//!   [`Stance::SimpleStand`] + [`Gait::Walk`] — так ведёт себя свежий `GraphHuman` (`sub_545720`
//!   пишет `0`/`0`/`2`, читатели проверяют `== 1`).
//! * **Бонус силы от имплантов/черт** (`+0x54`): [`turn_start_mp`] берёт `strength_bonus`
//!   параметром; имплантов нет, вызывающий передаёт `0` явно (с `TODO` на месте вызова).
//! * **Флаг боевого режима `sub_5C3800`**: [`route_cost`]/[`spend_mp`] берут
//!   `mp_accounting_enabled` (как `global` у [`super::path::PassField::accessible`]). Это «игрок
//!   видит враждебное тело» (Hex-Rays; `GameScene::combat_mode` выводит из [`super::vision`]); имя
//!   перевёрнуто: `sub_5C3800` возвращает `true`, когда учёт ВЫКЛЮЧЕН.
//!
//! `MPLimitDrv` в click-to-move игрока не участвует: набор флагов (`0x8FBB`) не содержит его бита
//! (`0x4`), маршрут обрывает только `StepLimitDrv` ([`hex_budget`]); для ИИ (другой набор флагов)
//! предполагать нельзя.
//! ОТСТУПЛЕНИЕ: `hexes * mp_per_hex` в [`route_cost`] — `saturating_mul`, а не `imul`; на
//! достижимых значениях (до 8134 гексов на `cybercenter.grid`) не наблюдается.
//! API без живого вызывающего: [`turn_cost`], [`max_weight`], [`is_overloaded`] верны и
//! протестированы, но `level::scene` их пока не зовёт. [`Stance::GuardStand`]: живое поле
//! `GraphHuman+52` (`PopulationPlacement::alert`) пишет `GameScene::recompute_alert_stances`
//! последним шагом загрузки.
//! Адреса: 0x690D58 sub_5165F0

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

/// Поза движения тела: [`is_crouching`](Stance::is_crouching) — единственное, что читает
/// [`mp_per_hex`]; `SimpleStand`/`GuardStand` различаются только в [`stance_change_cost`] (переход
/// между ними бесплатен).
/// **ОТДЕЛЬНЫЙ тип от [`crate::model::species::Stance`]**: тот — полный ключ анимации
/// (`SimpleStand`, `GuardStand`, `Sit`, `Suit`), здесь нужен бит «присел ли», а `model` уже зависит
/// от `logic` (обратная зависимость дала бы цикл). Связаны без потерь через [`From`]:
/// `Sit`<->`Crouch`, `Suit` -> `SimpleStand` (платит как стоящий).
/// [`Stance::SimpleStand`] — [`Default`], потому что так ведёт себя `GraphHuman` с конструктора, а
/// не потому что пишет `2`: `sub_545720` пишет `+44 = 0`, `+48 = 0`, `+52 = 2` (`0x545763`+, рекон
/// `0x545720`), все читатели `+48` проверяют строго `== 1` (рекон `0x527930`, обход семи). `0`
/// отличается от `2` только в [`stance_change_cost`]; эта причуда не воспроизводится.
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

/// Скорость тела — `GraphHuman+44` (рекон `0x545F70`): `1` бег, `2` ходьба.
/// Пишется только [`set_gait`] (с вето [`can_run`]); читают [`mp_per_hex`],
/// [`super::movement::action_for`] и `PopulationPlacement::run_speed`/`walk_speed`. [`Gait::Walk`]
/// — [`Default`]: `sub_545720` ставит `+44` в `0`, читатели проверяют `== 1`, так что всё не-«бег»
/// — ходьба (`0x545720`); в отличие от позы, смена походки ничего не стоит.
/// Адреса: 0x545F70
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Gait {
    #[default]
    Walk,
    Run,
}

/// Ячейка `suit` в `armors.txt` для скафандра — ЕДИНСТВЕННОЕ значение, которое отвергает броневая
/// половина [`can_run`].
/// **Данные, не дизассемблер**: оригинал проверяет `armour[+100] == 6` (`sub_53BC40`, из
/// `sub_514A70`); таблица, переводящая шесть написаний `suit` в числа, не читалась. `6` приходится
/// на `scuba`, если счёт 1-базный по порядку первого появления в колонке (`norm`, `suit1`, `suit2`,
/// `suit4`, `suit3`, `scuba` — порядок не числовой). Вывод по ОДНОЙ опоре: вторая
/// («`species/space.txt` — единственный вид с настоящим `Suit`-блоком») опровергнута перемером (18
/// из 34 матриц несут одинаковый блок `Suit`). Записано как вывод (рекон `0x514A70`, `status:
/// partial`).
pub const SCUBA_SUIT: &str = "scuba";

/// Слот [`PlacedCharacter::items`], откуда берётся надетая броня ≙ `slot[+8]`, фильтр `classOf(...)
/// == 16` (`sub_514A70`); соседний с `crate::logic::hold::HANDS_SLOT`.
pub const BODY_SLOT: &str = "body";

/// Броневая половина `sub_514A70`: разрешается ли ячейка [`BODY_SLOT`] в броню с колонкой `suit` =
/// [`SCUBA_SUIT`].
/// Ячейка — ключ `item_sets.txt`, раскрывается через [`inventory::fill`] (как
/// [`weigh_equipment_cell`]) с запасом прямого [`ItemTables`] для сырого `sys_name`. Решает ПЕРВАЯ
/// найденная броня (как единственное чтение `slot[+8]`); `body` в данных раскрывается не больше чем
/// в одну (скафандр — `armor_5`).
/// Адреса: sub_514A70
#[must_use]
pub fn wears_scuba(character: &PlacedCharacter, items: &ItemTables, sets: &ItemSets) -> bool {
    character
        .items
        .iter()
        .filter(|(slot, _)| *slot == BODY_SLOT)
        .flat_map(|(_, names)| names)
        .any(|name| worn_armor_suit(name, items, sets) == Some(SCUBA_SUIT))
}

/// Ячейка `suit` первой брони, в которую раскрывается одно имя ячейки снаряжения, или `None` —
/// по-ячеечная половина [`wears_scuba`].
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
        // Вообще не ключ `item_sets.txt`: сырой `sys_name` из `armors.txt` (в данных 0 ячеек, но
        // рукописное всё равно читаем).
        ContainerContents::UnknownSet(set_name) => {
            items.armors.get(&set_name).map(|armor| armor.suit.as_str())
        }
        ContainerContents::Empty | ContainerContents::UnparsedSet(_) => None,
    }
}

/// `sub_514A70`: может ли тело бежать вообще; `false` заставляет [`set_gait`] выставить [`Gait::Walk`].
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
/// Три члена: **`wears_scuba`** — колонка `suit` (дизассемблер доходит до `armour[+100] == 6`, что
/// `6` = `scuba` — вывод, [`SCUBA_SUIT`]); **`class`** — `Autocannon`/`Rocket` из `hold_type` через
/// дизассемблированную цепочку `sub_535B70` → `sub_547A50` → `sub_449850`
/// ([`WeaponClass::from_hold_type`]; что `weapon[+180] == 4` autocannon и `== 5` rocket — вывод
/// рекона `0x514A70`, `partial`); **`run_clip_count`** — клипов в клетке `(stance, class, Run)`
/// ([`super::movement::walking_clip_pool`]): члена НЕТ в оригинале, он делает ЦЕЛЬ вето явной,
/// чтобы машину состояний не просили о клипе, которого нет в данных. Замер по 35 двуногим
/// `species/*.txt` (88 блоков с `Run`): 61 обнуляют ровно `{Autocannon, Rocket}` (те два оружейных
/// случая), 21 не обнуляют ничего, 6 расходятся.
/// Шесть расхождений: `armyuser`/`newarmyuser` обнуляют и `Cannon` (`sub_514A70` его не вето —
/// оригинал дал бы бежать, порт отказывает; в данных 0 таких тел); `big_rat` заполняет `Autocannon`
/// в `Run` (клип есть, класс держит порт согласным с `sub_514A70`; `police_dept` запись 42 —
/// настоящее тело) и `Guard Stand` обнуляет только `Rocket` (поза живая, случай достижим);
/// `Sit`-блок `mortimer` заполнен для `Run` ТОЛЬКО под `Grenade` (тест
/// `mortimer_can_only_run_crouched_with_a_grenade`). Тело без единого клипа `Run` порт тоже
/// отвергает, оригинал нет — у девяти таких видов пуста и `Walk` (декоративные, расхождение
/// ненаблюдаемо).
/// Корпус (`tests/logic_movepoints.rs`): из 735 тел `Section::People` **682 могут бежать**; 30
/// отвергнуты за автопушку/ракетницу, 17 — нет клипов `Run`, 6 — скафандр. Эти 6 отвергнуты дважды
/// (все `spacemarine`, у `space.txt` нет `Simple Stand` `Run`): член скафандра на данных не меняет
/// вердиктов, удаление валит только юнит-тесты (проверено мутацией); остаётся, потому что
/// `sub_514A70` проверяет его ПЕРВЫМ, а `canCrouch` (`sub_514AF0`) — только этот тест.
/// Адреса: sub_514A70
#[must_use]
pub fn can_run(wears_scuba: bool, class: WeaponClass, run_clip_count: usize) -> bool {
    !wears_scuba
        && !matches!(class, WeaponClass::Autocannon | WeaponClass::Rocket)
        && run_clip_count > 0
}

/// Что сделал один вызов [`set_gait`]: `sub_545F70` различает ровно эти случаи, потому что событие
/// `0x17` («походка сменилась») рассылает только НАСТОЯЩАЯ смена.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GaitChange {
    /// Чем походка СТАЛА после вызова, а не что просили.
    pub gait: Gait,
    /// `true`, когда вызов реально сменил её (`v3 != result` в `sub_545F70`).
    /// Аналог рассылки `0x17` у порта — инвалидировать пересчитываемое (`mp_per_hex`, оверлей
    /// досягаемости); просьба о той же походке не должна стоить волнового обхода.
    pub changed: bool,
    /// `true`, когда запрошен [`Gait::Run`], а [`can_run`] отказал.
    /// Оригинал отказывает ПОДМЕНОЙ, не отвержением: `result = 2` (ходьба), поле пишется,
    /// вызывающему не сообщается. Флаг нужен только для диагностики порта.
    pub vetoed: bool,
}

/// `sub_545F70` (рекон `0x545F70`): запросить походку, получить ту, в которой тело окажется.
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
/// **Смена походки бесплатна** (в отличие от парной `sub_545FC0`, [`stance_change_cost`], `7` MP).
/// Вместе с [`set_stance`] это целиком `Switch2Run`/`Switch2Sit`/`Switch2Stand` (`sub_5731D0` `gait
/// = 1, stance = 2`; `sub_573240` `gait = 2, stance = 1`; `sub_5732F0` `gait = 2, stance = 2`), их
/// собирает `GameScene::switch_to_run`/`switch_to_sit`/`switch_to_stand`; о позе эта функция ничего
/// не знает.
/// Адреса: sub_545F70
#[must_use]
pub fn set_gait(current: Gait, requested: Gait, can_run: bool) -> GaitChange {
    // `if (!canRun) result = 2 else result = a2` — вето подменяет ходьбой ЧТО БЫ ни просили: запись
    // не пропускается, отказ не сообщается.
    let gait = if can_run { requested } else { Gait::Walk };
    GaitChange {
        gait,
        changed: gait != current,
        vetoed: requested == Gait::Run && !can_run,
    }
}

/// `sub_57EA80`: цена в MP за ОДИН гекс.
/// Порядок несущий: присед умножает ПЕРВЫМ, бег делит ВТОРЫМ, итог зажимается снизу `1.0` до
/// усечения:
///
/// ```text
/// cost = (hex_cost_factor2 - dexterity / hex_cost_factor3) * hex_cost_factor1
/// if crouching:   cost *= hex_cost_crouch_factor    // FIRST
/// if running:     cost /= hex_cost_run_factor        // SECOND
/// if cost < 1.0:  cost = 1.0
/// mp_per_hex = (int) cost                            // cvttss2si: TRUNCATION, not rounding
/// ```
///
/// При данных (`hex_cost_crouch_factor` = `2.0`) порядок присед/бег ДОКАЗУЕМО ненаблюдаем:
/// умножение на степень двойки в IEEE 754 без потерь (проверено по `dexterity` `0..300`). На
/// произвольные коэффициенты это НЕ обобщается: перебор 2 000 000 выборок нашёл 4 расходящиеся
/// пары. Порядок всё равно закодирован буквально по дизассемблеру (присед, затем бег); тест
/// `hex_cost_order_is_literally_crouch_then_run_for_factors_where_it_is_observable`, поиск тройки —
/// `tests::derive_a_crouch_run_order_divergence` (`#[ignore]`).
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
    // `as i32` по неотрицательному f32 усекает к нулю, как `cvttss2si`; `cost >= 1.0` благодаря
    // зажиму выше, неоднозначности знака нет.
    cost as i32
}

/// Сырая формула `sub_5165F0` с зажимом `max(0, value)` прохода заполнения `sub_5C39D0`: оригинал
/// показывает значение только после зажима, поэтому незажатого варианта нет.
///
/// ```text
/// mp = (int)((strength + strength_bonus) * mps_for_turn_strength_factor
///            - carried_weight * mps_for_turn_weight_factor)
/// mp = max(0, mp)
/// ```
///
/// `strength_bonus` — вклад имплантов/черт (`+0x54`); имплантов нет, вызывающий передаёт `0` явно.
/// Адреса: sub_5165F0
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

/// `max_weight = (strength + strength_bonus) / max_weight_factor` — предел для [`is_overloaded`].
/// **`strength_bonus` здесь отсутствовал, нашёл эмуляторный оракул**
/// (`crates/kdgame/oracle/gold/max_weight.tsv`). Доказано дизассемблером: `sub_516B20` читает
/// `[+0x54] + [+0x2C]` до деления —
/// ```text
/// 0x516b2d  mov ecx, [eax + 0x54]      ; the bonus term
/// 0x516b30  add ecx, [eax + 0x2c]      ; the base
/// 0x516b3a  divss xmm0, [0x703ebc]     ; / max_weight_factor
/// ```
/// — та же пара, что у [`turn_start_mp`] (`sub_5165F0`, `0x5165ff`/`0x516602`). Без бонуса тело с
/// имплантом силы получало низкий предел и ЛОЖНУЮ перегрузку, а у перегруженного бюджет шагов
/// нулевой.
#[must_use]
pub fn max_weight(strength: i32, strength_bonus: i32, unit_inv: &UnitInv) -> f32 {
    (strength + strength_bonus) as f32 / unit_inv.max_weight_factor
}

/// Превышает ли `carried_weight` [`max_weight`] — первый тест `sub_581A90`, вынесенный предикатом
/// (и аргумент [`hex_budget`], где он решает), чтобы подсказку `weight_overload` можно было
/// показать независимо от числа бюджета.
#[must_use]
pub fn is_overloaded(
    carried_weight: f32,
    strength: i32,
    strength_bonus: i32,
    unit_inv: &UnitInv,
) -> bool {
    carried_weight > max_weight(strength, strength_bonus, unit_inv)
}

/// Бюджет остановки движения `StepLimitDrv` В ГЕКСАХ — вся `sub_581A90` (слот 3 vtable
/// `HumanMoveStrategy` `0x694904`):
///
/// ```text
/// if (carriedWeight > maxWeight) return 0;   // an OVERLOADED body does not move at all
/// return sub_5B23E0(stats) / this[+8];       // MP / mp_per_hex, integer divide
/// ```
///
/// **Перегруз — АРГУМЕНТ, а не то, что вызывающему «доверено» свернуть**: прежний контракт
/// («перегруженный подаёт `mp = 0`») не соблюдал никто. `sub_581A90` проверяет вес сама на каждый
/// вызов до MP; [`CharacterMovement::overloaded`] считается рядом с `mp_per_hex`. **Боевого гейта
/// нет**: ни она, ни вызывающий `sub_5C03E0` не спрашивают `sub_5C3800`. Гейтится боем оверлей
/// досягаемости `sub_530530` (`sub_5C3800() || cost <= budget + 1`,
/// `GameScene::overlay_anchor_budget_hexes`). Парное списание — `sub_518DF0` ([`spend_mp`]).
/// Адреса: sub_581A90
#[must_use]
pub fn hex_budget(mp: i32, mp_per_hex: i32, overloaded: bool) -> u32 {
    if overloaded || mp <= 0 || mp_per_hex <= 0 {
        return 0;
    }
    (mp / mp_per_hex) as u32
}

/// `sub_518DF0`: снять `cost` MP с ЖИВОГО баланса с зажимом на нуле — единственный шов списания порта.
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
/// `mp_accounting_enabled` — боевой режим `sub_5C3800` наоборот (она возвращает `true`, когда учёт
/// ВЫКЛЮЧЕН): `false` = вне боя = баланс как есть. Выводит из зрения `GameScene` (`combat_mode`);
/// для самого флага только Hex-Rays (рекон `0x5C3800`). **Любой источник MP — один вызов этой
/// функции.** Живые вызывающие: пошаговое списание [`super::movement::MovingBody`] (`UpdateMPDrv`)
/// и поправка НАЧАЛА ХОДА `GameScene::begin_side_turn` (`sub_530710` шаг 5,
/// `PopulationPlacement::mp_correction`); поворот ([`turn_cost`]) и `use` подключаются вызовом со
/// своей ценой (`tests::spend_mp_takes_any_cost_not_just_a_per_hex_one`).
/// **Не воспроизведён ранний выход `owner_flags & 0x100000`** (бит сущности, проверяемый ДО боевого
/// гейта): рекон смысл не установил, слова флагов сущности у порта нет — записано, а не приближено
/// выдуманным предикатом.
/// Адреса: sub_5C3800
#[must_use]
pub fn spend_mp(current_mp: i32, cost: i32, mp_accounting_enabled: bool) -> i32 {
    if !mp_accounting_enabled {
        return current_mp;
    }
    (current_mp - cost).max(0)
}

/// Ядро `sub_572470` (`0x572636`–`0x572690`): ЦЕНА маршрута из `hexes` гексов или, когда тело не по
/// карману и учёт включён, ОТРИЦАТЕЛЬНАЯ НЕХВАТКА, которую оригинал подставляет вместо цены
/// («красное число, которое видит игрок, — нехватка»).
///
/// ```text
/// if overloaded: price is 0, the move is refused regardless (weight_overload hint)
/// hexes = wave-search distance to the target (caller's job, not this function's)
/// cost = hexes * mp_per_hex                     // integer multiply
/// if cost > current_mp and accounting is on:
///     cost = current_mp - cost                  // NEGATIVE = shortfall
/// ```
///
/// Повороты и смены позы в `hexes` не входят ([`turn_cost`]/[`stance_change_cost`]). **`0`
/// неоднозначен** («перегружен» и «настоящий нулевой маршрут») — различать вызывающему
/// (`overloaded` или `hexes == 0`; [`is_overloaded`],
/// [`GameScene::cursor_route_cost`](crate::level::scene::GameScene::cursor_route_cost)).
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

/// `sub_527830`: ЦЕНА в MP поворота лицом к `to_angle` от `from_angle` (радианы), шаг на 1 MP —
/// [`UnitInv::turn_threshold_radians`].
///
/// ```text
/// delta = fmod(|from_angle - to_angle|, 2*pi)
/// if delta > pi: delta = 2*pi - delta            // shorter side of the circle
/// cost = ceil(delta / turn_threshold_radians)
/// ```
///
/// # ДОКАЗАНО ДИЗАССЕМБЛЕРОМ
///
/// `sub_527830` (`0x527830..0x5278C4`) — эта формула инструкция в инструкцию и ЕДИНСТВЕННЫЙ
/// производитель цены поворота: `sub_5AE170` зовёт её и отдаёт в `sub_5ADFC0`, который кладёт
/// снимком в `RotateActivity+0x2C` (дальше `GameScene::advance_active_rotation`).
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
/// Четыре константы прочитаны БАЙТАМИ из образа (Hex-Rays дважды врал о float-константах).
/// `0x703F64` держит `0x3FC90FDA` — на один ULP НИЖЕ `f32` `pi/2`; `unit_inv.txt` кампании
/// перезаписывает его [`UnitInv::turn_threshold_radians`] = `pi/4` (`0x3F490FDB`). Оба вызова CRT
/// идут в DOUBLE с сужением до `f32`, но `f32`-арифметика порта совпадает на всех точках эталона:
/// `fmod` точен, а `ceil` от `f32` — целое.
/// **ДОКАЗАНО ИСПОЛНЕНИЕМ** (`oracle/gold/turn_cost.tsv`, 1248 точек):
/// `tools/gen_gold_movepoints.py` гоняет байты `0x527848..0x5278C0` в эмуляторе
/// (`tools/emu_oracle.py`) по 8 курсам × 26 целям × 6 значениям `turn_angle_for_1mp`,
/// `tests/oracle_m5_movepoints.rs` сверяет бит в бит (порог получен исполнением плиты парсера
/// `0x5313B8`, `mulss` на `0x3C0EFA35` = `f32(pi/360)`).
/// Расхождения: возвращается `u32`, у оригинала знаковый `int` (на всех входах совпадают);
/// **`turn_angle_for_1mp = 0` оригинал оценивает каждый поворот в [`i32::MIN`] (`divss` на ноль,
/// `cvttss2si` → `0x80000000`), порт в `0`** — `as u32` в Rust насыщается
/// (`oracle_m5_movepoints::the_zero_threshold_is_the_ports_single_knowing_divergence`). При `90.0`
/// (порог `pi/4`) разворот на 180° стоит `4` MP, полный оборот — `8` за два вызова по 180°
/// (`tests::a_full_circle_costs_eight_mp_across_two_half_turns`), а не за один с `delta == 2*pi`
/// (свёртка даёт `0`).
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

/// Гейт `mps_for_pose_change` из `sub_545FC0`: `Simple Stand <-> Guard Stand` бесплатно
/// ([`Stance::is_crouching`] у обоих `false`); платит только переход через линию стоя/присед —
/// [`UnitInv::mps_for_pose_change`](super::unit_inv::UnitInv::mps_for_pose_change) (`7`).
///
/// ```text
/// if (v8 == 1 && v9 == 2 || v8 == 2 && v9 == 1) {   // the REAL 1<->2 flip, nothing else
///     v16 = -dword_703EA4;                          // mps_for_pose_change = 7
///     sub_518DF0(mp, v16);                          // spend_mp
/// }
/// ```
///
/// ОТКРЫТО: ПЕРВЫЙ переворот позы оригинала, возможно, бесплатен, а порт всегда списывает.
/// `sub_545720` создаёт режим с `+48 = 0`, не `2`; тест `(new == 1 && old == 2) || (new == 2 && old
/// == 1)` при `old == 0` не выполнен — первый присед такого тела ничего не стоит (поле пишется,
/// событие `0x18` летит, `sub_518DF0` не зовётся). У порта состояния `0` нет. Не исправлено, потому
/// что достижимость не установлена: зависит от того, перезаписывает ли `+48` в `2` что-то при
/// спавне (кандидаты `sub_547770`, `sub_4463A0`, `sub_633AB0` не прослежены; рекон `0x545720`,
/// `UNRESOLVED`); четвёртая поза ради возможно недостижимой скидки в 7 MP — большая выдумка, чем
/// скидка.
#[must_use]
pub fn stance_change_cost(from: Stance, to: Stance, unit_inv: &UnitInv) -> i32 {
    if from.is_crouching() == to.is_crouching() {
        0
    } else {
        unit_inv.mps_for_pose_change
    }
}

/// `sub_514AF0` (`canCrouch`): может ли тело присесть.
/// Вся функция — ПЕРВЫЙ тест [`can_run`] (проверка скафандра без двух оружейных членов и без счёта
/// клипов; рекон `0x514A70`: «близнец `sub_514AF0`, только скафандр»). Отдельная функция, а не
/// [`can_run`] с заглушками: два вето — РАЗНЫЕ наборы тестов.
/// Члена «есть клип `Sit`» НЕТ: блок `Sit` пуст у целых видов, которые приседают нормально
/// (`civilian.txt`); поза оценивается и списывается с анимацией или без (7 MP через `sub_545FC0`
/// без поиска клипа); ответ порта на пустой `Sit` — запасной рендер
/// (`crate::level::scene::StancePools`), а не вето.
#[must_use]
pub fn can_crouch(wears_scuba: bool) -> bool {
    !wears_scuba
}

/// Почему [`set_stance`] отказал в запрошенной позе; `None` в [`StanceChange::refused`] — запрошена
/// поза, в которой тело уже.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StanceRefusal {
    /// `sub_527F40`: `if (mp >= dword_703EA4) return 1; if (a2) *a2 = 3; return 0;` — тело не может
    /// оплатить [`stance_change_cost`], вызывающему отдаётся
    /// [`StanceRefusal::REASON_NOT_ENOUGH_MP`].
    /// **Код `3` — СООБЩЕНИЕ, а не серая кнопка**: единственный вызывающий `sub_561630` при `0`
    /// отдаёт код в `sub_52F380` (`3` → `aiu_no_mps`) и показывает `sub_56E350`. Кнопки гасит
    /// `sub_571D00`: `sub_464830(v3, 1, sub_514AF0(...))` для `game.button.sit` и `sub_464830(v3,
    /// 0, sub_514A70(...))` для `game.button.run` — предикаты [`can_crouch`]/[`can_run`], баланс не
    /// смотрят (рекон `0x573240`).
    /// Адреса: sub_527F40
    NotEnoughMovePoints,
    /// [`can_crouch`] сказал «нет» — тело в скафандре.
    /// Оригинал выражает это состоянием `enabled` кнопки `game.button.sit` (`sub_571D00`), а не
    /// кодом отказа, так что номера оригинала у этого случая нет.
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

/// Что сделал один вызов [`set_stance`] — брат [`GaitChange`] с двумя вещами, которых у смены
/// походки нет: ЦЕНОЙ и возможностью отказа.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StanceChange {
    /// Чем поза СТАЛА после вызова, а не что просили.
    pub stance: Stance,
    /// `true`, когда вызов реально сменил позу (`if (*(this+12) != v9)` в `sub_545FC0` — тест
    /// рассылки события `0x18`).
    /// Аналог у порта — инвалидация пересчитываемого (`mp_per_hex`, оверлей досягаемости, пулы
    /// клипов);
    /// просьба о той же позе не должна стоить волнового обхода. Запрос `Simple Stand -> Guard
    /// Stand` ВЫСТАВИТ флаг (поле меняется) при цене `0` — см. [`Self::cost`].
    pub changed: bool,
    /// Что списал [`stance_change_cost`]: `7` в данных за настоящий переворот стоя<->присед, `0` за
    /// всё прочее, включая отказ.
    /// Списывает ВЫЗЫВАЮЩИЙ через [`spend_mp`] — баланса у модуля нет.
    pub cost: i32,
    /// Почему ничего не произошло. `Some(_)` означает `changed == false` и `cost == 0`.
    pub refused: Option<StanceRefusal>,
}

/// `sub_545FC0` (рекон `0x545FC0`) с предпроверкой `sub_527F40` впереди: запросить позу, получить
/// ту, в которой тело окажется, и что оно за неё должно.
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
/// Факты: **цена за ПЕРЕВОРОТ, а не за запись** (`Simple Stand <-> Guard Stand` бесплатно: тест
/// `1<->2` по ТАКТИЧЕСКОМУ полю `+48`, [`stance_change_cost`]); **отказ — отказ, а не подмена** (в
/// отличие от [`set_gait`], где `sub_545F70` молча пишет `2`; здесь поле не пишется,
/// [`StanceRefusal::REASON_NOT_ENOUGH_MP`]); **гейт MP ПЕРВЫЙ, вето скафандра ВТОРОЕ**
/// (`sub_527F40` — в обработчике кнопки до записи полей, `sub_514AF0` — внутри ветки `a2 == 1`;
/// бедное тело в скафандре получает код `3`, а не молчаливый отказ); **предпроверка боем НЕ
/// гейтится намеренно** (`sub_527F40` сравнивает сырой баланс с `7` без `sub_5C3800`: неспособный
/// платить не меняет позу и вне боя; воспроизведено, а не «исправлено»); **анимации перехода нет**
/// (`sub_449800` зовёт `vtable+116(this, rand(), a3, 0.5f)` — полусекундное затухание, 7 MP уходят
/// мгновенно).
/// `requested` равна текущей позе — `changed: false, cost: 0, refused: None`. `current_mp` — [`Option`]: баланс есть не у каждого тела (`None` — техника, торговцы), и тогда гейт
/// ПРОПУСКАЕТСЯ, а не читается как `0` (иначе отказывало бы всем таким телам: асимметрия, которой у
/// оригинала нет); такому телу ничего не списывается.
/// Адреса: sub_527F40 sub_527F40 sub_545FC0 sub_545FC0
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
    // `sub_527F40`, зовётся вызывающим ДО `sub_545FC0`. Гейту есть что сказать только об изменении,
    // которое чего-то стоит; `Simple Stand <-> Guard Stand` бесплатно и перед ним не ставится.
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

/// Факты движения [`PlacedCharacter`], посчитанные один раз (см. [`character_movement`]): снимок
/// при загрузке, а не живой баланс.
/// `Serialize`/`Deserialize` — снимок формул движения едет в сейве внутри тела.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterMovement {
    pub dexterity: i32,
    pub strength: i32,
    /// Сумма `weight` всех носимых предметов, которые порт смог разрешить (чего в ней нет —
    /// [`Self::unweighed_items`]).
    pub carried_weight: f32,
    pub max_weight: f32,
    pub overloaded: bool,
    pub turn_start_mp: i32,
    pub mp_per_hex: i32,
    /// Диагностика частей [`PlacedCharacter::items`], которым порт не смог приписать `weight`,
    /// формата `"<call>(<name>)"` (`"ammo(du_shell)"`, `"key(old_key)"`, `"money(500)"`);
    /// [`Self::carried_weight`] их НЕ включает —
    /// сообщается, а не молча считается невесомым.
    pub unweighed_items: Vec<String>,
}

/// Мост [`PlacedCharacter`] → [`CharacterMovement`]: статы из `people.txt`
/// ([`PeopleTables::people`]), вес из пяти таблиц предметов ([`ItemTables`]) ЧЕРЕЗ
/// [`super::inventory::fill`]; через [`ItemTables::kind_of`](super::items::ItemTables::kind_of)
/// напрямую нельзя — терялась большая часть носимого веса.
/// **`PlacedCharacter::items` — ключи `item_sets.txt`, а не голые `sys_name`**: ячейка снаряжения
/// `Scripts/Spawn/<level>.txt` называет СТРОКУ `item_sets.txt`, чья `content` — целый
/// [`super::things::ThingScript`] (`armor_2` → `armor(some_armor_sys_name)`; `eagle6_normal` →
/// `weapon(eagle6, standart_police_shell, 7)`). Измерено: **100% из 3166 ячеек — ключи
/// `item_sets.txt`**; прежний прогон `kind_of` по имени ячейки оставлял **1562 (49%)
/// невзвешенными**. [`super::inventory::fill`] — готовая машина раскрытия; прямой `kind_of` —
/// только когда имя не ключ набора (в данных 0 таких).
/// В [`CharacterMovement::unweighed_items`] после раскрытия остаются: `"ammo(..)"`
/// ([`ItemInstance::Ammo`], у `ammunition.txt` нет `weight`); `"key(..)"` (таблицы нет);
/// `"money(..)"` (не физический объект); `"info(..)"` (запись энциклопедии, в данных нет);
/// `"<call>(<name>)"` ([`super::inventory::UnresolvedItem`], набор назвал предмет без таблицы: две
/// ошибки авторов `weapon(henric_specialist, ...)`/`weapon(hustav44, ...)`);
/// `"unknown_set(..)"`/`"unparsed_set(..)"` (не строка `item_sets.txt` либо одна из двух, которые
/// не разбирает сам оригинал: `set_body`/`set_knee_left`; в `Scripts/Spawn/*.txt` не встречаются).
/// Оружие с патронами считает вес САМОГО оружия.
/// `None`, когда `character.person` не разрешается в `people.people`: у `tech.txt` свой столбец
/// `movepoints` — другая система. `stance`/`gait` — значения СНИМКА (все вызывающие дают
/// `SimpleStand` + `Walk`; позже [`CharacterMovement::mp_per_hex`] пересчитывается [`mp_per_hex`] в
/// момент, как `sub_583730`); `strength_bonus` — тоже переданный `0` ([`turn_start_mp`]). Поза и
/// походка свежего тела — то, что пишет `sub_545720`.
#[must_use]
#[allow(clippy::too_many_arguments)] // one table/reference per real input this function needs;
                                     // Группировка в структуру лишь переносит счёт аргументов, а не
                                     // уменьшает его.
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

/// Цена гекса для ТЕХНИКИ — конструктор `StrategyDetail::VehicleMoveStrategy` (`sub_57F2C0`), целиком:
///
/// ```text
/// *(this + 1) = 4 - sub_4714C0(sub_5B23E0(entity)) / 25;   // integer divide
/// if ( *(this + 1) <= 0 ) *(this + 1) = 1;                  // clamped at ONE, not zero
/// ```
///
/// Числа — ЛИТЕРАЛЫ в коде, не факторы `helper.txt`: техника `hex_cost_factor1/2/3` не читает,
/// поэтому отдельная функция, а не аргумент [`mp_per_hex`]; при том же dexterity техника заметно
/// дешевле человека (`(1.2 - dex/100) * 10`) — это движка, не выбор порта.
/// ⚠️ **`dexterity` — рассуждённое чтение**: дизассемблер читает `+100` блока параметров
/// (`sub_4714C0` = `return *(this + 25)`), какая колонка `tech.txt` там, не установлено (тринадцать
/// посторонних вызывающих читают тот же геттер). `dexterity` — единственная колонка с вменяемым
/// диапазоном (40..70), и тот же стат делит формула человека.
#[must_use]
pub fn vehicle_mp_per_hex(dexterity: i32) -> i32 {
    (4 - dexterity / 25).max(1)
}

/// Факты движения техники — аналог [`character_movement`] по `tech.txt`.
/// **MP техники — КОНСТАНТА таблицы** (`movepoints`), не формула: нет силы, веса, перегруза; бюджет
/// `VehicleMoveStrategy` (`sub_581B00`) — целиком `MP / цена гекса`, у человека (`sub_581A90`) ещё
/// ноль для перегруза и масштаб по позе и походке. `None` для `sys_name`, которого нет в `tech.txt`
/// (зеркало поиска по `people.txt`).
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

/// Раскрыть ОДНО имя ячейки снаряжения (ключ `item_sets.txt`) через [`inventory::fill`]: `weight`
/// каждого — в `carried_weight`, остальное диагностикой в `unweighed_items`; запас — прямой
/// [`ItemTables::kind_of`], когда `name` не ключ набора. `pub` ради ЖИВОГО пересчёта веса:
/// снаряжение меняется после загрузки (подбор, торговля, перетаскивание), а таблицы сцены живут
/// весь уровень.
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
            // Достижимо только для пустого `name` (пустой слот раскрывается в пустой `Vec`);
            // оставлено вместо `unreachable!()`, раз сигнатура не запрещает.
        }
        ContainerContents::UnknownSet(set_name) => {
            // Не ключ `item_sets.txt` — запасной прямой поиск, чтобы рукописный/модовый сырой
            // `sys_name` получил вес (в данных 0 ячеек).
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
