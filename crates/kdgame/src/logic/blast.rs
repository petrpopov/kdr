//! Брошенная граната и взрыв, который она наносит ЖИВЫМ ТЕЛАМ.
//!
//! Арифметика уже есть и здесь не переписывается; модуль — проводка, как [`super::attack`] — проводка для выстрела:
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
//! В игру подключено `level::scene::GameScene::throw_between`, до которого доходят и клавиша `V`, и `AiWorld::fire` (через `GameScene::fire_between`, когда в руках граната).
//!
//! ⚠️ **Две разные кривые затухания, и они НЕ взаимозаменяемы.** [`super::explosion::falloff`] — кривая для ОБЪЕКТОВ (фиксированное плато в метр), её использует [`super::explosion::Blast::breaks_body`], решая, уступает ли декорация. [`super::explosion::body_falloff`] — кривая для ЖИВЫХ ТЕЛ (плато в треть радиуса взрыва, затем обратный куб),
//! и только её может брать этот модуль. Обе дизассемблированы по отдельности (заметки `explosion`).

use super::attack;
use super::damage::{self, DamageOutcome, Resistances};
use super::explosion::{self, Blast};
use super::grenade;
use super::health::Health;
use super::items::DamageType;
use super::rng::Lehmer;
use super::unit_inv::UnitInv;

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

/// Разрешить один бросок гранаты от намерения до посадки: слот `0xD` `ThrowActivity` (`sub_5BC750`, `0x5BC85B..0x5BC89A`) со слагаемым точности `sub_5AE600`.
///
/// # Броска на попадание нет, а порт считал, что есть
///
/// Прежняя ревизия разыгрывала [`attack::hits`] против процента точности и сообщала `OnAim` или `Scattered`, с пометкой ВЫВОД, потому что ничто не доказывало, что гранаты идут через сравнение выстрела. Не идут. Ответ `sub_527310` масштабируется на `0.01f`
/// (`0x5B7114`, `mulss xmm0, [0x6822ec]`, та же константа, что у [`attack::hit_probability`]), хранится на активности и СЖИМАЕТ круг разброса: `radius * (1.0f - p)` в `0x5BC872`. Ни с каким розыгрышем не сравнивается.
///
/// ⇒ разброс у каждого броска; верный бросок разбрасывается на ноль. Полный дизассемблер и оба места вызова, строящие активность, — в доке [`grenade`].
///
/// # Цена ГСЧ
///
/// Ровно **два розыгрыша** на состоявшийся бросок, оба внутри [`grenade::scatter_landing`], и **ни одного**, когда бросок отклонён по дальности. От точности это число не зависит: короткого замыкания для верного броска нет, в отличие от [`attack::hits`].
///
/// `distance` — от позиции БРОСАЮЩЕГО до точки прицела: и `sub_5BC750` (разброс), и `sub_5B6E20`/`sub_567EE0` (точность) зовут `sub_546990` на бросающей сущности и меряют до прицела, так что обе формулы получают одно число.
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
}

// Поля «немоделируемые пулы» здесь нет намеренно. Взрыв доставляет только виды из `explosion::DELIVERED_KINDS`: `1`, `5`, `6` (strike, explosive, flame), и `damage::route` отправляет ВСЕ ТРИ в пул здоровья (flame после сопротивления, остальные прямо). `DamageOutcome::UnmodelledPool`
// по этому пути недостижим, и поле под него всегда было бы пустым. Shock и electric доходят до тела другим путём, если вообще; когда он найдётся, место ему там, а не пустой вектор здесь.

/// Числовой код вида урона в его [`DamageType`].
///
/// Коды из задокументированного переключателя `damage::route`: 1, 3, 5 идут в здоровье без сопротивления, 6 в здоровье с сопротивлением, 2 и 4 в немоделируемые пулы. Всё остальное, включая 0, даёт [`DamageType::None`] или [`DamageType::Unknown`].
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

/// Доставить взрыв набору живых тел.
///
/// Каждая цель обрабатывается независимо, в заданном порядке. Дистанция меряется до ТОЧКИ цели, а не до ограничивающего бокса: меряет ли оригинал до точки или до бокса, разведка не решила; `distance_to_box` зовётся с теми же `low` и `high`, чтобы сохранить порядок накопления оригинала (`y, x, z`),
/// но вырожденный нулевой бокс даёт евклидово расстояние до точки. Это допущение порта, а не восстановленное поведение.
#[must_use]
pub fn deliver(blast: &Blast, inv: &UnitInv, targets: &[BlastTarget]) -> Vec<BlastHit> {
    let mut hits = Vec::new();

    for target in targets {
        // ДОПУЩЕНИЕ ПОРТА: меряем до точки, не до бокса. Порядок накопления y, x, z оригинала сохранён через distance_to_box, но при low == high бокс вырожден.
        let distance = explosion::distance_to_box(blast.point, target.position, target.position);
        if !explosion::reaches(distance, blast.radius) {
            continue;
        }

        let factor = explosion::body_falloff(distance, blast.radius);

        let mut health_lost: i32 = 0;

        for &(kind, entry_amount) in &blast.damage {
            if !explosion::delivers_kind(kind) {
                continue;
            }

            let amount = entry_amount * factor;
            let damage_type = damage_type_of_kind(kind);
            let outcome = damage::route(amount, damage_type, target.resistances);

            match outcome {
                DamageOutcome::Health(points) => health_lost += points,
                // Недостижимо на этом пути (заметка у `BlastHit`). Сопоставлено явно, а не подстановкой: расширение `DELIVERED_KINDS` или смена того, что `route` делает с доставленным видом, сделает эту ветку видимой, вместо того чтобы молча глотать урон.
                DamageOutcome::UnmodelledPool { .. } | DamageOutcome::Nothing => {}
            }
        }

        let mut health_after = target.health;
        health_after.apply_delta(-health_lost);
        let died = health_after.is_dead();
        let torn_apart = damage::tears_the_body_apart(health_lost, inv);

        hits.push(BlastHit {
            id: target.id,
            distance,
            falloff: factor,
            health_lost,
            health_after,
            died,
            torn_apart,
        });
    }

    hits
}
