//! Арифметика очков движения (MP): цена гекса, очки на начало хода, стоимость маршрута, поворота и
//! смены позы. Чистая логика: тело по пути водит [`crate::logic::movement`], баланс ОДИН на тело (живой
//! `i32`, `stats[+0x0C]`) хранит `PopulationPlacement::current_mp`; формулы берутся из
//! [`crate::logic::unit_inv::UnitInv`].
//!
//! # Что воспроизводит модуль
//! * [`mp_per_hex`] — `sub_57EA80`; [`turn_start_mp`] — `sub_5165F0` с зажимом `max(0, value)` из
//!   `sub_5C39D0`; [`spend_mp`] — `sub_518DF0`, единственный шов списания; [`route_cost`] — ядро
//!   `sub_572470`, `0x572636`–`0x572690`; [`hex_budget`] — вся `sub_581A90` (`0` для
//!   ПЕРЕГРУЖЕННОГО, иначе `MP / mp_per_hex` вниз), боевого гейта нет.
//! * [`turn_cost`] и [`stance_change_cost`] — дизассемблированные факты (своего `sub_*` в рекон
//!   нет).
//!
//! # Жизненный цикл MP
//! 0. **После расстановки уровня** оригинал пересчитывает ход всем существам (`[ДИЗ
//!    0x50DBC0…0x50DC17]`, маска `0x700`, `sub_516550` + `sub_5205F0`/`sub_5206F0`, `0xFF`,
//!    `0x3B0000`, `call 0x527570`). У порта шага нет: `{ВЫВ}` `current_mp` инициализируется при
//!    постройке населения (`load_population`); `None` — где очков нет (техника, торговцы).
//! 1. **Начало хода стороны**: [`turn_start_mp`] ПРИСВАИВАЕТСЯ каждому телу
//!    ([`crate::logic::turn::mp_restore`], `sub_51FCC0`); остаток не переносится, боем не гейтится.
//! 2. **До первого шага**: [`hex_budget`] решает, потянет ли тело хоть гекс (`sub_5BB8B0`,
//!    [`crate::logic::movement`]).
//! 3. **За каждый вошедший гекс**: [`spend_mp`] снимает `mp_per_hex`, затем [`hex_budget`] решает
//!    про следующий (`sub_5BBA40`); остаток `MP mod price` не сгорает.
//! 4. **Максимум нигде не хранится**: HUD (`sub_56C440`) зовёт `sub_5165F0` каждый кадр как
//!    знаменатель шкалы (масштаб плывёт с весом рюкзака), поэтому «из скольких» пересчитывать
//!    [`turn_start_mp`].
//!
//! # Чего модуль не ведёт
//! * **MP на поворот ([`turn_cost`]) и `use` (3 MP)**: в оригинале платные, здесь пока не
//!   списываются; подключение — один вызов [`spend_mp`].
//! * **[`Stance`] и [`Gait`]** живые у каждого тела (`GraphHuman+48`/`+44`), пишутся
//!   [`set_stance`]/[`set_gait`] и пересчитывают [`CharacterMovement::mp_per_hex`] как
//!   `sub_583730`. Снимок строится на `SimpleStand` + `Walk`: свежий `GraphHuman` (`sub_545720`
//!   пишет `0`/`0`/`2`, читатели проверяют `== 1`).
//! * **Бонус силы от имплантов/черт** (`+0x54`): [`turn_start_mp`] берёт `strength_bonus`
//!   параметром; имплантов нет, вызывающий передаёт `0`.
//! * **Флаг боевого режима `sub_5C3800`**: [`route_cost`]/[`spend_mp`] берут
//!   `mp_accounting_enabled`. Имя перевёрнуто: `sub_5C3800` возвращает `true`, когда учёт ВЫКЛЮЧЕН
//!   (`GameScene::combat_mode` выводит режим из [`crate::logic::vision`]).
//!
//! `MPLimitDrv` в click-to-move игрока не участвует: набор флагов `0x8FBB` не содержит его бита
//! `0x4`, маршрут обрывает только `StepLimitDrv` ([`hex_budget`]); для ИИ предполагать нельзя.
//! ОТСТУПЛЕНИЕ: `hexes * mp_per_hex` в [`route_cost`] — `saturating_mul`, а не `imul`; на
//! достижимых значениях (до 8134 гексов на `cybercenter.grid`) не наблюдается.
//! Адреса: 0x690D58 sub_5165F0

use crate::logic::inventory::{self, ContainerContents, ItemInstance};
use crate::logic::item_sets::ItemSets;
use crate::logic::items::{ItemKind, ItemTables};
use crate::logic::people::PeopleTables;
use crate::logic::spawn_runtime::PlacedCharacter;
use crate::logic::unit_inv::UnitInv;
use crate::model::species::WeaponClass;
use serde::{Deserialize, Serialize};

mod species_bridge;

#[cfg(test)]
mod tests;

/// Поза движения тела: [`is_crouching`](Stance::is_crouching) — единственное, что читает
/// [`mp_per_hex`]; `SimpleStand`/`GuardStand` различаются только в [`stance_change_cost`] (переход
/// между ними бесплатен). **Отдельный тип от [`crate::model::species::Stance`]** (полный ключ
/// анимации): `model` зависит от `logic`, обратная зависимость дала бы цикл; связаны через [`From`]
/// (`Sit`<->`Crouch`, `Suit` -> `SimpleStand`). [`Default`] = `SimpleStand`, как у `GraphHuman` с
/// конструктора: `sub_545720` пишет `+44 = 0`, `+48 = 0`, `+52 = 2` (`0x545763`+), читатели `+48`
/// проверяют строго `== 1` (рекон `0x527930`); `0` отличается от `2` только в
/// [`stance_change_cost`], эта причуда не воспроизводится.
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

/// Скорость тела — `GraphHuman+44` (рекон `0x545F70`): `1` бег, `2` ходьба. Пишется только
/// [`set_gait`] (с вето [`can_run`]). [`Gait::Walk`] — [`Default`]: `sub_545720` ставит `0`,
/// читатели проверяют `== 1` (`0x545720`); в отличие от позы, смена походки ничего не стоит.
/// Адреса: 0x545F70
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Gait {
    #[default]
    Walk,
    Run,
}

/// Ячейка `suit` в `armors.txt` для скафандра — единственное значение, которое отвергает броневая
/// половина [`can_run`]. **Данные, не дизассемблер**: оригинал проверяет `armour[+100] == 6`
/// (`sub_53BC40`, из `sub_514A70`), таблица написаний `suit` -> число не читалась. `6` = `scuba`
/// при 1-базном счёте по порядку первого появления в колонке (`norm`, `suit1`, `suit2`, `suit4`,
/// `suit3`, `scuba`). Вывод по одной опоре: вторая («`species/space.txt` — единственный вид с
/// `Suit`-блоком») опровергнута (18 из 34 матриц несут такой блок); рекон `0x514A70`, `status:
/// partial`.
pub const SCUBA_SUIT: &str = "scuba";

/// Слот [`PlacedCharacter::items`], откуда берётся надетая броня ≙ `slot[+8]`, фильтр `classOf(...)
/// == 16` (`sub_514A70`); соседний с `crate::logic::hold::HANDS_SLOT`.
pub const BODY_SLOT: &str = "body";

/// Броневая половина `sub_514A70`: разрешается ли ячейка [`BODY_SLOT`] в броню с колонкой `suit` =
/// [`SCUBA_SUIT`]. Ячейка — ключ `item_sets.txt`, раскрывается через [`inventory::fill`] (запас —
/// прямой [`ItemTables`] для сырого `sys_name`). Решает ПЕРВАЯ найденная броня (как единственное
/// чтение `slot[+8]`).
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

/// `sub_514A70`: может ли тело бежать вообще; `false` заставляет [`set_gait`] выставить
/// [`Gait::Walk`].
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
/// Члены: **`wears_scuba`** (колонка `suit`, `6` = `scuba` — вывод, [`SCUBA_SUIT`]); **`class`**
/// (`Autocannon`/`Rocket` из `hold_type`: `sub_535B70` → `sub_547A50` → `sub_449850`,
/// [`WeaponClass::from_hold_type`]; `[+180] == 4`/`5` — вывод рекона `0x514A70`, `partial`);
/// **`run_clip_count`** — клипов в клетке `(stance, class, Run)`
/// ([`crate::logic::movement::walking_clip_pool`]): члена НЕТ в оригинале, он не даёт просить у машины
/// состояний клип, которого нет в данных. Замер по 35 двуногим `species/*.txt` (88 блоков с `Run`):
/// 61 обнуляют ровно `{Autocannon, Rocket}`, 21 ничего, 6 расходятся: `armyuser`/`newarmyuser`
/// обнуляют и `Cannon` (оригинал дал бы бежать; тел 0); `big_rat` заполняет `Autocannon` в `Run`;
/// `Guard Stand` обнуляет только `Rocket`; `Sit`-блок `mortimer` заполнен для `Run` ТОЛЬКО под
/// `Grenade` (`mortimer_can_only_run_crouched_with_a_grenade`). Тело без клипа `Run` порт
/// отвергает, оригинал нет — у девяти таких видов пуста и `Walk` (декоративные). Корпус
/// (`tests/logic_movepoints.rs`): из 735 тел `Section::People` бегут 682; 30 отвергнуты за
/// автопушку/ракетницу, 17 — нет клипов `Run`, 6 — скафандр (дважды: все `spacemarine`). Член
/// скафандра на данных вердиктов не меняет, но остаётся: `sub_514A70` проверяет его ПЕРВЫМ, а
/// `canCrouch` (`sub_514AF0`) — только его.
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
/// Вместе с [`set_stance`] это `Switch2Run`/`Switch2Sit`/`Switch2Stand` (`sub_5731D0` `gait = 1,
/// stance = 2`; `sub_573240` `gait = 2, stance = 1`; `sub_5732F0` `gait = 2, stance = 2`), собирает
/// их `GameScene::switch_to_*`; о позе функция не знает.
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

/// `sub_57EA80`: цена в MP за ОДИН гекс. Порядок несущий: присед умножает ПЕРВЫМ, бег делит ВТОРЫМ,
/// итог зажимается снизу `1.0` до усечения:
///
/// ```text
/// cost = (hex_cost_factor2 - dexterity / hex_cost_factor3) * hex_cost_factor1
/// if crouching:   cost *= hex_cost_crouch_factor    // FIRST
/// if running:     cost /= hex_cost_run_factor        // SECOND
/// if cost < 1.0:  cost = 1.0
/// mp_per_hex = (int) cost                            // cvttss2si: TRUNCATION, not rounding
/// ```
///
/// При данных (`hex_cost_crouch_factor` = `2.0`) порядок присед/бег ненаблюдаем (умножение на
/// степень двойки точно, проверено по `dexterity` `0..300`), но на произвольные коэффициенты это не
/// обобщается (2 000 000 выборок дали 4 расходящиеся пары), поэтому порядок закодирован буквально:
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

/// Сырая формула `sub_5165F0` с зажимом `max(0, value)` прохода заполнения `sub_5C39D0` (оригинал
/// показывает только зажатое значение).
///
/// ```text
/// mp = (int)((strength + strength_bonus) * mps_for_turn_strength_factor
///            - carried_weight * mps_for_turn_weight_factor)
/// mp = max(0, mp)
/// ```
///
/// `strength_bonus` — вклад имплантов/черт (`+0x54`); имплантов нет, вызывающий передаёт `0`.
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
/// `strength_bonus` обязателен: `sub_516B20` читает `[+0x54] + [+0x2C]` до деления (оракул
/// `crates/kdgame/oracle/gold/max_weight.tsv`); без него тело с имплантом силы получало ЛОЖНУЮ
/// перегрузку, а у перегруженного бюджет шагов нулевой.
/// ```text
/// 0x516b2d  mov ecx, [eax + 0x54]      ; the bonus term
/// 0x516b30  add ecx, [eax + 0x2c]      ; the base
/// 0x516b3a  divss xmm0, [0x703ebc]     ; / max_weight_factor
/// ```
/// Та же пара, что у [`turn_start_mp`] (`sub_5165F0`, `0x5165ff`/`0x516602`).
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
/// Перегруз — АРГУМЕНТ: `sub_581A90` сама проверяет вес на каждый вызов до MP
/// ([`CharacterMovement::overloaded`] считается рядом с `mp_per_hex`). **Боевого гейта нет**: ни
/// она, ни вызывающий `sub_5C03E0` не спрашивают `sub_5C3800`; боем гейтится оверлей досягаемости
/// `sub_530530` (`sub_5C3800() || cost <= budget + 1`, `GameScene::overlay_anchor_budget_hexes`).
/// Парное списание — `sub_518DF0` ([`spend_mp`]).
/// Адреса: sub_581A90
#[must_use]
pub fn hex_budget(mp: i32, mp_per_hex: i32, overloaded: bool) -> u32 {
    if overloaded || mp <= 0 || mp_per_hex <= 0 {
        return 0;
    }
    (mp / mp_per_hex) as u32
}

/// `sub_518DF0`: снять `cost` MP с ЖИВОГО баланса с зажимом на нуле — единственный шов списания
/// порта.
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
/// `mp_accounting_enabled` — `sub_5C3800` наоборот (`true` = учёт ВЫКЛЮЧЕН): `false` = вне боя =
/// баланс как есть; сам флаг — только Hex-Rays (рекон `0x5C3800`). **Любой источник MP — один вызов
/// этой функции.** Живые вызывающие: [`crate::logic::movement::MovingBody`] (`UpdateMPDrv`) и поправка
/// начала хода `GameScene::begin_side_turn` (`sub_530710` шаг 5, `mp_correction`); поворот
/// ([`turn_cost`]) и `use` подключаются так же
/// (`tests::spend_mp_takes_any_cost_not_just_a_per_hex_one`). **Не воспроизведён ранний выход
/// `owner_flags & 0x100000`** (бит сущности, ДО боевого гейта): смысл рекон не установил, слова
/// флагов сущности у порта нет — записано, а не выдумано.
/// Адреса: sub_5C3800
#[must_use]
pub fn spend_mp(current_mp: i32, cost: i32, mp_accounting_enabled: bool) -> i32 {
    if !mp_accounting_enabled {
        return current_mp;
    }
    (current_mp - cost).max(0)
}

/// Ядро `sub_572470` (`0x572636`–`0x572690`): ЦЕНА маршрута из `hexes` гексов или, когда тело не по
/// карману и учёт включён, ОТРИЦАТЕЛЬНАЯ НЕХВАТКА (красное число, которое видит игрок).
///
/// ```text
/// if overloaded: price is 0, the move is refused regardless (weight_overload hint)
/// hexes = wave-search distance to the target (caller's job, not this function's)
/// cost = hexes * mp_per_hex                     // integer multiply
/// if cost > current_mp and accounting is on:
///     cost = current_mp - cost                  // NEGATIVE = shortfall
/// ```
///
/// Повороты и смены позы в `hexes` не входят. **`0` неоднозначен** («перегружен» и «нулевой
/// маршрут»): различает вызывающий (`overloaded` или `hexes == 0`; [`is_overloaded`],
/// [`GameScene::cursor_route_cost`](crate::level::scene::GameScene::cursor_route_cost)).
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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
/// производитель цены поворота: `sub_5AE170` отдаёт её в `sub_5ADFC0`, тот кладёт снимком в
/// `RotateActivity+0x2C` (`GameScene::advance_active_rotation`).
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
/// Константы прочитаны БАЙТАМИ из образа (Hex-Rays врал о float). `0x703F64` держит `0x3FC90FDA` —
/// на ULP НИЖЕ `f32` `pi/2`; `unit_inv.txt` кампании перезаписывает его
/// [`UnitInv::turn_threshold_radians`] = `pi/4` (`0x3F490FDB`). CRT считает в DOUBLE с сужением, но
/// `f32`-арифметика порта совпадает на всех точках эталона (`fmod` точен, `ceil` от `f32` — целое).
/// **ДОКАЗАНО ИСПОЛНЕНИЕМ** (`oracle/gold/turn_cost.tsv`, 1248 точек):
/// `tools/gen_gold_movepoints.py` гоняет байты `0x527848..0x5278C0` в эмуляторе по 8 курсам × 26
/// целям × 6 значениям `turn_angle_for_1mp`, `tests/oracle_m5_movepoints.rs` сверяет бит в бит
/// (порог — плита парсера `0x5313B8`, `mulss` на `0x3C0EFA35` = `f32(pi/360)`). Расхождения:
/// возвращается `u32` (у оригинала знаковый `int`, на входах совпадают); **`turn_angle_for_1mp = 0`
/// оригинал оценивает каждый поворот в [`i32::MIN`] (`divss` на ноль, `cvttss2si` → `0x80000000`),
/// порт в `0`** (`as u32` насыщается;
/// `oracle_m5_movepoints::the_zero_threshold_is_the_ports_single_knowing_divergence`). При `90.0`
/// (порог `pi/4`) разворот на 180° стоит `4` MP, полный оборот — `8` за два вызова по 180°
/// (`tests::a_full_circle_costs_eight_mp_across_two_half_turns`), а не за один с `delta == 2*pi`.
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

/// Гейт `mps_for_pose_change` из `sub_545FC0`: `Simple Stand <-> Guard Stand` бесплатно; платит
/// только переход через линию стоя/присед —
/// [`UnitInv::mps_for_pose_change`](crate::logic::unit_inv::UnitInv::mps_for_pose_change) (`7`).
///
/// ```text
/// if (v8 == 1 && v9 == 2 || v8 == 2 && v9 == 1) {   // the REAL 1<->2 flip, nothing else
///     v16 = -dword_703EA4;                          // mps_for_pose_change = 7
///     sub_518DF0(mp, v16);                          // spend_mp
/// }
/// ```
///
/// ОТКРЫТО: ПЕРВЫЙ переворот позы оригинала, возможно, бесплатен, а порт всегда списывает:
/// `sub_545720` создаёт режим с `+48 = 0`, и тест `1<->2` при `old == 0` не выполнен — первый
/// присед такого тела ничего не стоит. У порта состояния `0` нет; не исправлено, потому что
/// достижимость не установлена (зависит от того, пишет ли что-то `+48 = 2` при спавне:
/// `sub_547770`, `sub_4463A0`, `sub_633AB0` не прослежены; рекон `0x545720`, `UNRESOLVED`), а
/// четвёртая поза ради скидки в 7 MP — большая выдумка, чем скидка.
#[must_use]
pub fn stance_change_cost(from: Stance, to: Stance, unit_inv: &UnitInv) -> i32 {
    if from.is_crouching() == to.is_crouching() {
        0
    } else {
        unit_inv.mps_for_pose_change
    }
}

/// `sub_514AF0` (`canCrouch`): может ли тело присесть. Вся функция — ПЕРВЫЙ тест [`can_run`]
/// (только скафандр; рекон `0x514A70`); отдельная, потому что два вето — РАЗНЫЕ наборы тестов.
/// Члена «есть клип `Sit`» нет: блок `Sit` пуст у целых видов, которые приседают нормально
/// (`civilian.txt`); при пустом `Sit` порт рисует запасной вариант
/// (`crate::level::scene::StancePools`), а не вето. Поза списывается через `sub_545FC0` без поиска клипа.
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
    /// [`StanceRefusal::REASON_NOT_ENOUGH_MP`]. **Код `3` — СООБЩЕНИЕ, а не серая кнопка**:
    /// `sub_561630` при `0` шлёт код в `sub_52F380` (`3` → `aiu_no_mps`) и показывает `sub_56E350`.
    /// Кнопки гасит `sub_571D00` через `sub_464830`: [`can_crouch`] (`sub_514AF0`,
    /// `game.button.sit`) и [`can_run`] (`sub_514A70`, `game.button.run`); баланс они не смотрят
    /// (рекон `0x573240`).
    /// Адреса: sub_527F40
    NotEnoughMovePoints,
    /// [`can_crouch`] сказал «нет» — тело в скафандре.
    /// Оригинал выражает это состоянием `enabled` кнопки `game.button.sit` (`sub_571D00`), а не
    /// кодом отказа, так что номера оригинала у этого случая нет.
    SuitForbidsCrouching,
}

impl StanceRefusal {
    /// `*a2 = 3` из `sub_527F40`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const REASON_NOT_ENOUGH_MP: i32 = 3;

    /// Числовой код отказа оригинала, где он есть.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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
    /// `true`, когда вызов реально сменил позу (`if (*(this+12) != v9)` в `sub_545FC0` — рассылка
    /// события `0x18`). Аналог у порта — инвалидация пересчитываемого (`mp_per_hex`, оверлей
    /// досягаемости, пулы клипов). `Simple Stand -> Guard Stand` ВЫСТАВИТ флаг при цене `0` — см.
    /// [`Self::cost`].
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
/// Факты: **цена за ПЕРЕВОРОТ, а не за запись** (тест `1<->2` по тактическому полю `+48`); **отказ
/// — отказ, а не подмена** (в отличие от [`set_gait`], где `sub_545F70` пишет `2`: поле не пишется,
/// [`StanceRefusal::REASON_NOT_ENOUGH_MP`]); **гейт MP ПЕРВЫЙ, вето скафандра ВТОРОЕ**
/// (`sub_527F40` в обработчике кнопки до записи, `sub_514AF0` в ветке `a2 == 1`: бедное тело в
/// скафандре получает код `3`); **боем предпроверка НЕ гейтится** (`sub_527F40` сравнивает сырой
/// баланс с `7` без `sub_5C3800`; воспроизведено); **анимации перехода нет** (`sub_449800` зовёт
/// `vtable+116(this, rand(), a3, 0.5f)`, 7 MP уходят мгновенно). `requested` == текущей позе —
/// `changed: false, cost: 0, refused: None`. `current_mp` — [`Option`]: `None` (техника, торговцы)
/// гейт ПРОПУСКАЕТ, а не читает как `0` (иначе отказывало бы всем таким телам); ничего не
/// списывается.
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
/// [`crate::logic::inventory::fill`] (прямой `kind_of` терял большую часть носимого веса).
/// **`PlacedCharacter::items` — ключи `item_sets.txt`, а не голые `sys_name`**: ячейка
/// `Scripts/Spawn/<level>.txt` называет СТРОКУ, чья `content` — целый
/// [`crate::logic::things::ThingScript`] (`armor_2` → `armor(some_armor_sys_name)`; `eagle6_normal` →
/// `weapon(eagle6, standart_police_shell, 7)`). Измерено: 100% из 3166 ячеек — ключи; `kind_of` по
/// имени ячейки оставлял 1562 (49%) невзвешенными. В [`CharacterMovement::unweighed_items`] после
/// раскрытия остаются: `"ammo(..)"` ([`ItemInstance::Ammo`], в `ammunition.txt` нет `weight`);
/// `"key(..)"`; `"money(..)"`; `"info(..)"`; `"<call>(<name>)"`
/// ([`crate::logic::inventory::UnresolvedItem`]: две ошибки авторов `weapon(henric_specialist,
/// ...)`/`weapon(hustav44, ...)`); `"unknown_set(..)"`/`"unparsed_set(..)"` (в
/// `Scripts/Spawn/*.txt` не встречаются). Оружие с патронами считает вес САМОГО оружия. `None`,
/// когда `character.person` не разрешается в `people.people` (у `tech.txt` свой столбец
/// `movepoints`). `stance`/`gait` — значения СНИМКА (`SimpleStand` + `Walk`, как пишет
/// `sub_545720`; позже [`mp_per_hex`] пересчитывается как `sub_583730`); `strength_bonus` —
/// переданный `0`.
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

/// Цена гекса для ТЕХНИКИ — конструктор `StrategyDetail::VehicleMoveStrategy` (`sub_57F2C0`),
/// целиком:
///
/// ```text
/// *(this + 1) = 4 - sub_4714C0(sub_5B23E0(entity)) / 25;   // integer divide
/// if ( *(this + 1) <= 0 ) *(this + 1) = 1;                  // clamped at ONE, not zero
/// ```
///
/// Числа — ЛИТЕРАЛЫ в коде, не факторы `helper.txt` (техника `hex_cost_factor1/2/3` не читает),
/// поэтому отдельная функция; при том же dexterity техника дешевле человека — это движка, не выбор
/// порта. ⚠️ **`dexterity` — рассуждённое чтение**: дизассемблер читает `+100` блока параметров
/// (`sub_4714C0` = `return *(this + 25)`), какая колонка `tech.txt` там — не установлено
/// (тринадцать посторонних вызывающих читают тот же геттер); `dexterity` — единственная колонка с
/// вменяемым диапазоном (40..70), и тот же стат делит формула человека.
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
