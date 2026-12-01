//! Брошенная граната и взрыв, который она наносит ЖИВЫМ ТЕЛАМ.
//!
//! Проводка готовой арифметики, как [`crate::logic::attack`] для выстрела:
//!
//! ```text
//! grenade::max_throw_distance     -- may this body reach that far at all?
//! grenade::throw_accuracy_percent -- how much the scatter circle SHRINKS by
//! grenade::scatter_landing        -- where inside that circle it actually falls (two draws)
//! explosion::Blast::from_grenade  -- the radius and the two damage entries it carries
//! explosion::body_falloff         -- how much of the blast survives the gap to each body
//! damage::route                   -- what each surviving damage entry is worth
//! health::Health::apply_delta     -- where it lands
//! damage::tears_the_body_apart    -- and whether the body comes apart
//! ```
//!
//! Подключено `level::scene::GameScene::throw_between` (клавиша `V` и `AiWorld::fire` через
//! `GameScene::fire_between`). **Две кривые затухания НЕ взаимозаменяемы**:
//! [`crate::logic::explosion::falloff`] — для ОБЪЕКТОВ (плато в метр,
//! [`crate::logic::explosion::Blast::breaks_body`]); [`crate::logic::explosion::body_falloff`] — для ЖИВЫХ ТЕЛ
//! (плато в треть радиуса, затем обратный куб); здесь нужна только вторая.

use crate::logic::attack;
use crate::logic::damage::{self, DamageOutcome, Resistances};
use crate::logic::explosion::{self, Blast};
use crate::logic::grenade;
use crate::logic::health::Health;
use crate::logic::items::DamageType;
use crate::logic::pick::{BODY_PICK_HEIGHT, BODY_PICK_RADIUS};
use crate::logic::rng::Lehmer;
use crate::logic::unit_inv::UnitInv;

/// Почему бросок отклонён. Ни одна из этих веток не трогает ГСЧ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThrowRejected {
    /// Цель дальше максимальной дистанции броска для этого тела.
    OutOfRange { max: f32, asked: f32 },
}

/// Исход разрешённого броска.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThrowResolved {
    /// [`grenade::throw_accuracy_percent`], `0..=100`. НЕ решает попал/мимо ([`resolve_throw`]).
    pub accuracy_percent: i32,
    /// Радиус круга, из которого разыграна точка посадки: [`grenade::scatter_radius`], сжатый на `1 - accuracy_percent * 0.01f`. Для верного броска ноль.
    pub scatter_radius: f32,
    /// Где граната оказалась. Равна точке прицела только при нулевом `scatter_radius`.
    pub landing: [f32; 3],
}

/// Разрешить один бросок гранаты от намерения до посадки: слот `0xD` `ThrowActivity` (`sub_5BC750`,
/// `0x5BC85B..0x5BC89A`) со слагаемым точности `sub_5AE600`.
///
/// **Броска на попадание нет**: ответ `sub_527310` масштабируется на `0.01f` (`0x5B7114`, `mulss
/// xmm0, [0x6822ec]`, как у [`attack::hit_probability`]), хранится на активности и СЖИМАЕТ круг
/// разброса: `radius * (1.0f - p)` (`0x5BC872`); ни с каким розыгрышем не сравнивается
/// ([`attack::hits`] тут не годится). Разброс у каждого броска, верный бросок разбрасывается на
/// ноль; дизассемблер и места вызова — в [`grenade`].
///
/// Ровно **два розыгрыша** на состоявшийся бросок (оба в [`grenade::scatter_landing`]), **ни
/// одного** при отказе по дальности; от точности не зависит. `distance` — от БРОСАЮЩЕГО до точки
/// прицела (`sub_5BC750`, `sub_5B6E20`, `sub_567EE0` зовут `sub_546990` на бросающей сущности).
pub fn resolve_throw(
    inv: &UnitInv,
    dexterity: i32,
    strength: i32,
    distance: f32,
    aim: [f32; 3],
    rng: &mut Lehmer,
) -> Result<ThrowResolved, ThrowRejected> {
    let max = grenade::max_throw_distance(inv, strength);
    if distance > max {
        return Err(ThrowRejected::OutOfRange {
            max,
            asked: distance,
        });
    }

    let accuracy_percent = grenade::throw_accuracy_percent(inv, dexterity, distance);
    // Целый процент `sub_527310`, превращённый в `+0x24` активности: ТОТ ЖЕ `* 0.01f`, что у пути выстрела, поэтому заимствован, а не выписан заново.
    let probability = attack::hit_probability(accuracy_percent);
    let scatter_radius = grenade::effective_scatter_radius(inv, dexterity, distance, probability);
    let landing = grenade::scatter_landing(aim, scatter_radius, rng);

    Ok(ThrowResolved {
        accuracy_percent,
        scatter_radius,
        landing,
    })
}

/// Одно живое тело, до которого может дойти взрыв.
///
/// ⚠️ **ДОПУЩЕНИЕ ПОРТА: броня здесь НЕ несётся и к урону взрыва НЕ применяется.** Разведка `sub_401760` (цикл взрыва по сущностям) нашла затухание тела и три записи урона, но шага, читающего поля брони, нет. Применяет ли оригинал броню к урону взрыва другим путём, не решено;
/// структура её опускает, чтобы порт не выдумывал множитель, которого не может доказать.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlastTarget {
    pub id: u32,
    pub position: [f32; 3],
    pub resistances: Resistances,
    pub health: Health,
    /// Цель — техника: посетитель дамагера `sub_585100` берёт только первую запись (в ОЗ, вид не читается), записи 2-3 (шок, электричество) технике ничего не делают ([`damage::apply_tech_block`] — та же развилка у пули).
    pub vehicle: bool,
    /// Мировой ящик тела `(низ, верх)`, до которого взрыв меряет расстояние: у оригинала — `entity+0x214..+0x22C` ({ДИЗ sub_401760 0x4017F0..0x401887}), ящик модели в мировой матрице тела (`sub_44B470`). Порт кладёт сюда ящик ПОЗЫ (габарит треугольников, по которым ходит пуля, [`crate::logic::pick::BodyCandidate::posed`]); `None` — позы нет (безоконный прогон), запасной цилиндр наведения ([`body_volume`]).
    pub volume: Option<([f32; 3], [f32; 3])>,
}

/// Что взрыв сделал с одним телом. Тела за радиусом взрыва в результате не появляются вовсе.
#[derive(Debug, Clone, PartialEq)]
pub struct BlastHit {
    pub id: u32,
    pub distance: f32,
    /// [`explosion::body_falloff`] на этой дистанции.
    pub falloff: f32,
    /// Всего очков здоровья снято по всем доставленным записям урона.
    pub health_lost: i32,
    pub health_after: Health,
    pub died: bool,
    pub torn_apart: bool,
    /// Строка ленты «Повреждение»: пары `(очки, вид)` по доставленным записям, одинаковые виды сложены, нули отсеяны (как [`damage::BlockOutcome::reported`] у пули).
    pub reported: Vec<(i32, DamageType)>,
    /// Очки `shock` (после сопротивления): мимо HP, в очки хода цели — ветка `sub_5844B0`, как у пули.
    pub shock: i32,
    /// Очки `electric` (после сопротивления): мимо HP, в канал точности цели.
    pub electric: i32,
}

// Путь ТЕЛ не фильтрует виды урона. Фильтр `0x430CE7..0x430CF6` (`kind ∉ {1,5,6}` → `0`) пишет в ЛОКАЛЬНУЮ копию блока `sub_430BD0` (`0x430C70..0x430CD3`: `[ebx..]` → `[ebp-0x48..]`) — она кормит только ломание объектов. Тела получают исходный блок раньше: `sub_40D4D0` зовёт `sub_401760(.., a4, стратегия)` ДО `sub_430B70`, а `sub_401760` лишь масштабирует три величины (`+0x20/+0x28/+0x30`) и отдаёт блок слоту 1 `DSBridge` → визитор `sub_584D60`, тот же, что у пули.
// Прежний фильтр порта съедал у тел shock/electric/energy: шоковые, электрическая и плазменные гранаты не наносили ничего (лог владельца: `dmg [(0,0),(2,15),(0,0)]`, `hp 32 -> 32`, в ленте пусто).

/// Числовой код вида урона в его [`DamageType`].
///
/// Коды из задокументированного переключателя `damage::route`: 1, 3, 5 идут в здоровье без сопротивления, 6 в здоровье с сопротивлением, 2 и 4 мимо здоровья. Всё остальное, включая 0, даёт [`DamageType::None`] или [`DamageType::Unknown`].
fn damage_type_of_kind(kind: i32) -> DamageType {
    match kind {
        0 => DamageType::None,
        1 => DamageType::Strike,
        2 => DamageType::Shock,
        3 => DamageType::Energy,
        4 => DamageType::Electric,
        5 => DamageType::Explosive,
        6 => DamageType::Flame,
        _ => DamageType::Unknown,
    }
}

/// «Граната вообще заденет эту цель» — те же правила слотов, что у [`deliver`], при идеальном
/// затухании (`falloff == 1`): `true`, если хоть одна доставленная запись даст положительные очки
/// здоровья, шока или электричества.
///
/// Нужно выбору гранаты ИИ ДО броска: `sub_5B7900` цели не получает (берёт первую гранату склада),
/// поэтому порт спрашивает цель заранее и исключает бесполезные пары. [ВЫВ] Отличие от 1.64 по
/// согласованию владельца: исключаются только гранаты без урона И без применимого эффекта у этой
/// цели; подбор гранат без цели не меняется.
///
/// Техника читает только первую запись (`vehicle` → слоты 2-3 не доставляются, как в [`deliver`]),
/// поэтому `police_shock_grenade` (`0 none` + `15 shock`) роботу не делает ничего, а `army_grenade`
/// (`90 strike`) снимает 90. У человека те же `15 shock` снимают очки хода — эффект применим, и
/// бросок по человеку сохраняется. Нулевой по здоровью, но применимый эффект (`shock`,
/// `electric`) тоже считается применимым.
#[must_use]
pub fn grenade_affects(
    grenade: &crate::logic::items::GrenadeInfo,
    vehicle: bool,
    resistances: Resistances,
) -> bool {
    let blast = Blast::from_grenade(grenade, [0.0; 3]);
    for (slot, &(kind, amount)) in blast.damage.iter().enumerate() {
        // Слот 1 техники — единственный доставляемый (`sub_585100`); остальные не трогают её вовсе.
        if vehicle && slot > 0 {
            break;
        }
        let damage_type = damage_type_of_kind(kind);
        // Тот же пропуск, что в [`deliver`]: ноль количества или неизвестный вид после масштаба.
        if amount.trunc() as i32 == 0
            || matches!(damage_type, DamageType::None | DamageType::Unknown)
        {
            continue;
        }
        if slot == 0 {
            // Слот 1 идёт в здоровье при ЛЮБОМ виде и без сопротивления (`damage::apply_block`).
            return true;
        }
        let points = match damage::route(amount, damage_type, resistances) {
            DamageOutcome::Health(points)
            | DamageOutcome::Shock(points)
            | DamageOutcome::Electric(points) => points,
            DamageOutcome::Nothing => 0,
        };
        if points > 0 {
            return true;
        }
    }
    false
}

/// Нижний и верхний угол объёма тела, до которого взрыв меряет расстояние: цилиндр наведения ([`BODY_PICK_RADIUS`], [`BODY_PICK_HEIGHT`]) от ступней, описанный осевым боксом.
/// {ПСК sub_401760} `0x4017F0..0x401887`: оригинал меряет до мирового AABB тела (`entity+0x214..+0x22C`, его строит `sub_44B470` из локального бокса модели), а не до точки ног. Это ЗАПАСНОЙ объём — для цели без ящика позы ([`BlastTarget::volume`]): у крупной техники (`battlemaster`, корпус на 3 м над ногами) цилиндр человека не доставал до точки разрыва на корпусе, и снаряд, попавший в робота, «не ловил никого».
pub(crate) fn body_volume(position: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    (
        [
            position[0] - BODY_PICK_RADIUS,
            position[1] - BODY_PICK_RADIUS,
            position[2],
        ],
        [
            position[0] + BODY_PICK_RADIUS,
            position[1] + BODY_PICK_RADIUS,
            position[2] + BODY_PICK_HEIGHT,
        ],
    )
}

/// Доставить взрыв набору живых тел.
///
/// Каждая цель обрабатывается независимо, в заданном порядке. Дистанция меряется до ОБЪЁМА тела ([`body_volume`]), как `sub_401760` меряет до бокса сущности; порядок накопления оригинала (`y, x, z`) сохраняет `distance_to_box`.
#[must_use]
pub fn deliver(blast: &Blast, inv: &UnitInv, targets: &[BlastTarget]) -> Vec<BlastHit> {
    let mut hits = Vec::new();

    for target in targets {
        let (low, high) = target
            .volume
            .unwrap_or_else(|| body_volume(target.position));
        let distance = explosion::distance_to_box(blast.point, low, high);
        if !explosion::reaches(distance, blast.radius) {
            continue;
        }

        let factor = explosion::body_falloff(distance, blast.radius);

        let mut health_lost: i32 = 0;
        // `v42` визитора: слот 1 присваивает, слоты 2-3 прибавляют только физические виды ([`damage::contributes_to_total`]); кормит порог разрыва.
        let mut total: i32 = 0;
        let mut shock: i32 = 0;
        let mut electric: i32 = 0;
        let mut reported: Vec<(i32, DamageType)> = Vec::new();
        let mut report = |points: i32, damage_type: DamageType| {
            if points == 0 {
                return;
            }
            match reported.iter_mut().find(|(_, seen)| *seen == damage_type) {
                Some((sum, _)) => *sum += points,
                None => reported.push((points, damage_type)),
            }
        };

        // Асимметрия слотов `sub_584D60` (как [`damage::apply_block`]): каждый слот пропускается при `amount == 0 || type == 0` после масштаба; слот 1 идёт в HP без сопротивления при любом виде, слоты 2-3 — через диспетчер `sub_5844B0` ([`damage::route`]).
        for (slot, &(kind, entry_amount)) in blast.damage.iter().enumerate() {
            // Техника: слот 1 визитора (`sub_585100`) — только первая запись, пропуск при нуле количества или вида ДО масштаба.
            if target.vehicle && slot > 0 {
                break;
            }
            let amount = entry_amount * factor;
            let damage_type = damage_type_of_kind(kind);
            if amount.trunc() as i32 == 0
                || matches!(damage_type, DamageType::None | DamageType::Unknown)
            {
                continue;
            }
            if slot == 0 {
                let points = amount.trunc() as i32;
                health_lost += points;
                total = points;
                report(points, damage_type);
                continue;
            }
            match damage::route(amount, damage_type, target.resistances) {
                DamageOutcome::Health(points) => {
                    health_lost += points;
                    report(points, damage_type);
                }
                DamageOutcome::Shock(points) => {
                    shock += points;
                    report(points, damage_type);
                }
                DamageOutcome::Electric(points) => {
                    electric += points;
                    report(points, damage_type);
                }
                DamageOutcome::Nothing => {}
            }
            if damage::contributes_to_total(damage_type) {
                total += amount.trunc() as i32;
            }
        }

        let mut health_after = target.health;
        health_after.apply_delta(-health_lost);
        let died = health_after.is_dead();
        let torn_apart = damage::tears_the_body_apart(total, inv);

        hits.push(BlastHit {
            id: target.id,
            distance,
            falloff: factor,
            health_lost,
            health_after,
            died,
            torn_apart,
            reported,
            shock,
            electric,
        });
    }

    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{DamageType, GrenadeInfo};

    fn grenade(
        basic_damage: i32,
        basic_type: DamageType,
        additional_damage: i32,
        additional_type: DamageType,
    ) -> GrenadeInfo {
        GrenadeInfo {
            range: 5,
            basic_damage,
            basic_damage_type: basic_type,
            additional_damage,
            additional_damage_type: additional_type,
            ..GrenadeInfo::default()
        }
    }

    /// Шоковая граната (`0 none` + `15 shock`) роботу не делает НИЧЕГО: техника несёт только
    /// первую запись урона (`deliver`), а у неё нулевой урон. Армейская (`90 strike`) его бьёт.
    #[test]
    fn a_damage_less_grenade_is_useless_against_a_robot_and_a_strike_one_is_not() {
        let shock = grenade(0, DamageType::None, 15, DamageType::Shock);
        let strike = grenade(90, DamageType::Strike, 5, DamageType::Flame);
        assert!(!grenade_affects(&shock, true, Resistances::default()));
        assert!(grenade_affects(&strike, true, Resistances::default()));
        // Тот же шок по ЧЕЛОВЕКУ — применимый эффект: очки хода.
        assert!(grenade_affects(&shock, false, Resistances::default()));
    }

    /// Сопротивление съедает эффект целиком: 15 шока при 100% — ноль, граната бесполезна. Ударная
    /// запись сопротивления не читает (слот 1 идёт в здоровье), 145% огня её не отменяет.
    #[test]
    fn resistances_can_turn_the_only_effect_into_nothing() {
        let shock = grenade(0, DamageType::None, 15, DamageType::Shock);
        assert!(!grenade_affects(
            &shock,
            false,
            Resistances {
                shock: 100,
                ..Resistances::default()
            }
        ));
        let fiery = grenade(10, DamageType::Flame, 0, DamageType::None);
        assert!(grenade_affects(
            &fiery,
            false,
            Resistances {
                flame: 145,
                ..Resistances::default()
            }
        ));
    }

    /// Пропуск слота требует НУЛЯ И количества, И вида (`deliver`): `0 shock` не доставляется.
    /// Слот 1 идёт в здоровье при любом виде без сопротивления — шок в нём бьёт и технику.
    #[test]
    fn a_zero_amount_slot_is_skipped_whatever_its_type() {
        let empty = grenade(0, DamageType::Shock, 0, DamageType::None);
        assert!(!grenade_affects(&empty, false, Resistances::default()));
        let first_slot_shock = grenade(5, DamageType::Shock, 0, DamageType::None);
        assert!(grenade_affects(
            &first_slot_shock,
            true,
            Resistances::default()
        ));
    }
}
