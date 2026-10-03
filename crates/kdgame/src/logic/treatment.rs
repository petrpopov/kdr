//! Лечение и штраф характеристик, который лечение снимает: `sub_52E540` (единственный путь лечения)
//! и `sub_526B50` (движок штрафа, которым управляют и лечение, и урон).
//!
//! # Одна процедура ранит характеристики и чинит их
//!
//! «Характеристики падают от ран и восстанавливаются ТОЛЬКО лечением» проект долго нёс голым
//! фактом; механизм теперь восстановлен — одна функция с обеих сторон.
//! У тела ПЯТЬ слотов штрафа `pool+23..+27` (`sub_51FAA0` пишет `this+j+23`, `sub_515D60` читает) —
//! пять слотов, пять характеристик. Двигает их только `sub_526B50(pool, delta)`:
//! * при ПОЛНОМ здоровье все пять обнуляются за один проход, что бы они ни держали;
//! * иначе каждый слот получает `delta / 5` целочисленно, с минимальной величиной единица в сторону
//!   знака, а `sub_51FAA0` срезает каждый слот снизу нулём.
//! Урон зовёт её с ПОЛОЖИТЕЛЬНОЙ дельтой (шаг периодического урона `sub_530710`), лечение — с
//! ОТРИЦАТЕЛЬНОЙ от реально восстановленного здоровья (`sub_52E540`): раны поднимают штраф, лечение
//! опускает; полное здоровье стирает его целиком, а не стачивает.
//! [`StatPenalties`] — этот движок. Из штрафа крейт пока ничего не вычитает — живой
//! характеристики-потребителя вне [`super::accuracy`] нет, а тот берёт числа у вызывающего, —
//! поэтому штраф смоделирован и проверен здесь, готовый к чтению, а не подключён к характеристикам,
//! которые ещё никто не пересчитывает.
//!
//! # Лечение — бюджет, а не число доз
//!
//! `applied = min(effect_value, remaining_charge)`, заряд списывается ровно этим, результат идёт
//! через ТОТ ЖЕ зажим [`super::health::Health::apply_delta`], что и урон. Внутри `sub_52E540` ничто
//! не масштабирует величину: ни `mechanics` лекаря, ни дистанция, ни характеристики пациента.
//! Значит, `charge` — пул ОЧКОВ лечения. Шипнутый `standart_medikit`: `basic_effect 6`, `charge 24`
//! — четыре полных применения по шесть, а не двадцать четыре использования. `advanced_medikit`
//! `15`/`45` (три), `medic_toolkit` `25`/`100` (четыре).
//!
//! # Что НЕ решено
//!
//! Откуда берётся сама величина эффекта до чтения `sub_52E540` (`*(payload+25)`), не прослежено —
//! формирует ли её выше по цепочке навык, неизвестно; модуль берёт её как данную.
//!
//! # Регенерация есть, но только от импланта
//!
//! Здоровье само не растёт: проход начала хода `sub_530710` лишь ОТНИМАЕТ его (шаг периодического
//! урона). Единственный способ лечиться без чужого медикита — НОСИТЬ постоянного медика:
//! `equipment.txt` `metabolism_accelerator` (+6) и `auto_medikit` (+9), оба `equipment_type =
//! medic`, `status = always`, `basic_effect_type = health`. Их тип эффекта писатель имплантов
//! `sub_516CD0` кладёт в `A[19]` — накопленный канал РЕГЕНЕРАЦИИ, а не бонус максимума HP.
//! **Тик найден:** конец обработчика начала хода сам питает `A[19]` через единственного писателя HP
//! `sub_5142C0` и, если что-то легло, играет ту же пару `sub_529C10` сообщение+`hit_medikit`, что
//! медикит, и проводит штраф через `sub_526B50(-actual)` (`[ДИЗ 0x530933..0x53098D]`). Носимый
//! медик `always` лечит раз за собственное начало хода через обычный зажим, целое тело ничего не
//! лечит и молчит, доза не иссякает. Сторона сцены — `GameScene::begin_side_turn` (комментарий «шаг
//! 7»); модуль намеренно собственного тика не предлагает: когда лечить, решает вызывающий.
//! `sub_5B4490`/`sub_5B85B0` остаются ДРУГИМ механизмом — лечение выбранным предметом / самолечение
//! ИИ — и не подменяют тик импланта.

use serde::{Deserialize, Serialize};

use super::health::Health;

/// Сколько слотов штрафа у тела — `sub_526B50` крутится ровно пять раз, и пять же характеристик
/// задевает рана.
pub const PENALTY_SLOTS: usize = 5;

/// Пять штрафов характеристик раненого тела, `pool+23..+27` у оригинала.
/// Каждый слот срезан нулём снизу (`if (a3 < 0) a3 = 0` в `sub_51FAA0`): штраф не становится
/// бонусом, сколько ни лечи.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StatPenalties {
    slots: [i32; PENALTY_SLOTS],
}

impl StatPenalties {
    #[must_use]
    pub const fn slots(&self) -> &[i32; PENALTY_SLOTS] {
        &self.slots
    }

    /// `sub_526B50(pool, delta)`.
    /// `delta` — по конвенции ОРИГИНАЛА, обратной дельте здоровья, из которой выводится: урон
    /// передаёт потерянные очки ПОЛОЖИТЕЛЬНЫМ числом, лечение — ОТРИЦАТЕЛЬНОЕ от восстановленных.
    /// [`Self::after_health_change`] — удобная обёртка.
    /// `at_full_health` замыкает всё: оригинал обнуляет все пять слотов, как только текущее равно
    /// максимуму, на `delta` вовсе не глядя.
    pub fn apply(&mut self, delta: i32, at_full_health: bool) {
        if at_full_health {
            self.slots = [0; PENALTY_SLOTS];
            return;
        }
        if delta == 0 {
            return;
        }
        // Целочисленное деление, затем собственная защита оригинала «не округлять ненулевую дельту
        // до нуля»: дельта меньше пяти всё равно двигает каждый слот на единицу.
        let mut step = delta / PENALTY_SLOTS as i32;
        if step == 0 {
            step = if delta > 0 { 1 } else { -1 };
        }
        for slot in &mut self.slots {
            *slot = (*slot + step).max(0);
        }
    }

    /// [`Self::apply`] от изменения здоровья вместо перевёрнутой дельты оригинала: `health_delta`
    /// отрицательна для урона и положительна для лечения (как у [`Health::apply_delta`]); знак
    /// переворачивается так же, как `sub_52E540` перед вызовом `sub_526B50`.
    pub fn after_health_change(&mut self, health_delta: i32, health: Health) {
        self.apply(-health_delta, health.current == health.max);
    }
}

/// Что сделало одно применение медикита.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Treatment {
    /// Очки, которые потратил медикит, — `min(effect, charge)` ДО зажима здоровья; ими списывается заряд.
    pub spent: i32,
    /// Очки, которые тело реально получило после зажима [`Health::apply_delta`] по `max`.
    /// Бывает меньше `spent`, когда пациент почти цел, и разница настоящая: заряд оригинал
    /// списывает по `spent`, а штраф характеристик проводит по этому числу.
    pub restored: i32,
    /// Что осталось в медиките.
    pub remaining_charge: i32,
}

/// Применяет медикит к телу порядком `sub_52E540`: взять `min(effect, charge)`, списать заряд,
/// прибавить к здоровью через общий зажим, затем измерить, что реально легло, и провести это через
/// штраф характеристик.
/// `None`, когда делать нечего: израсходованный медикит (`charge <= 0`) или неположительный эффект.
/// `sub_5142C0` оригинала на нулевую дельту ничего бы не сделал; «лечения не было» вызывающему
/// полезнее, чем `Treatment` из нулей.
#[must_use]
pub fn treat(
    health: &mut Health,
    penalties: &mut StatPenalties,
    effect: i32,
    charge: i32,
) -> Option<Treatment> {
    if charge <= 0 || effect <= 0 {
        return None;
    }
    let spent = effect.min(charge);
    let before = health.current;
    health.apply_delta(spent);
    let restored = health.current - before;
    penalties.after_health_change(restored, *health);
    Some(Treatment {
        spent,
        restored,
        remaining_charge: charge - spent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Шипнутый `standart_medikit`: эффект 6, заряд 24 — четыре применения, а не двадцать четыре.
    #[test]
    fn a_medikits_charge_is_a_pool_of_points_not_a_use_count() {
        let mut health = Health {
            current: 1,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        let mut charge = 24;
        let mut applications = 0;
        while let Some(done) = treat(&mut health, &mut penalties, 6, charge) {
            charge = done.remaining_charge;
            applications += 1;
        }
        assert_eq!(
            applications, 4,
            "24 points of charge at 6 a time is four uses"
        );
        assert_eq!(charge, 0);
        assert_eq!(health.current, 25);
    }

    /// Последнее применение берёт то, что осталось в заряде, а не полный эффект.
    #[test]
    fn the_final_application_spends_only_what_is_left() {
        let mut health = Health {
            current: 0,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        let done = treat(&mut health, &mut penalties, 15, 4).expect("a partial charge still heals");
        assert_eq!(done.spent, 4);
        assert_eq!(done.restored, 4);
        assert_eq!(done.remaining_charge, 0);
    }

    /// Израсходованный медикит не делает ничего и говорит об этом.
    #[test]
    fn a_spent_medikit_treats_nobody() {
        let mut health = Health {
            current: 5,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        assert_eq!(treat(&mut health, &mut penalties, 6, 0), None);
        assert_eq!(health.current, 5);
    }

    /// Лечение почти целого тела тратит полную дозу, но восстанавливает лишь то, что влезает: два
    /// числа намеренно раздельны.
    #[test]
    fn spent_and_restored_differ_when_the_patient_is_nearly_whole() {
        let mut health = Health {
            current: 98,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        let done = treat(&mut health, &mut penalties, 15, 45).expect("treats");
        assert_eq!(done.spent, 15, "the charge is debited by the full dose");
        assert_eq!(done.restored, 2, "but only two points fit");
        assert_eq!(done.remaining_charge, 30);
    }

    /// Урон поднимает каждый слот штрафа на пятую часть потерянных очков.
    #[test]
    fn a_wound_raises_every_penalty_slot_by_a_fifth() {
        let mut penalties = StatPenalties::default();
        // 50 очков урона: delta = +50 по конвенции оригинала.
        penalties.apply(50, false);
        assert_eq!(penalties.slots(), &[10; PENALTY_SLOTS]);
    }

    /// Рана меньше пяти всё равно двигает каждый слот — собственная защита оригинала «не округлять до нуля».
    #[test]
    fn a_wound_smaller_than_five_still_moves_every_slot_by_one() {
        let mut penalties = StatPenalties::default();
        penalties.apply(2, false);
        assert_eq!(penalties.slots(), &[1; PENALTY_SLOTS]);
    }

    /// Слоты срезаны нулём: переизлечение слабо раненого тела не превращает штраф в бонус.
    #[test]
    fn healing_past_the_penalty_floors_at_zero_rather_than_going_negative() {
        let mut penalties = StatPenalties::default();
        penalties.apply(10, false); // every slot at 2
        penalties.apply(-500, false);
        assert_eq!(penalties.slots(), &[0; PENALTY_SLOTS]);
    }

    /// Полное здоровье стирает штраф одним проходом, как бы глубок он ни был: оригинал проверяет
    /// `current == max` ДО того, как смотрит на дельту.
    #[test]
    fn full_health_wipes_the_penalty_in_one_pass() {
        let mut penalties = StatPenalties::default();
        penalties.apply(500, false);
        assert_eq!(penalties.slots(), &[100; PENALTY_SLOTS]);
        // Одно очко лечения, но оно достраивает тело.
        penalties.apply(-1, true);
        assert_eq!(penalties.slots(), &[0; PENALTY_SLOTS]);
    }

    /// Обёртка по здоровью переворачивает знак: урон (отрицательная дельта здоровья) обязан ПОДНЯТЬ
    /// штраф — именно эту путаницу она и предотвращает.
    #[test]
    fn the_health_driven_wrapper_flips_the_sign() {
        let wounded = Health {
            current: 50,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        penalties.after_health_change(-50, wounded);
        assert_eq!(penalties.slots(), &[10; PENALTY_SLOTS]);

        penalties.after_health_change(25, wounded);
        assert_eq!(penalties.slots(), &[5; PENALTY_SLOTS]);
    }

    /// Лечение, достраивающее тело, снимает штраф тем же путём.
    #[test]
    fn treatment_that_completes_a_body_clears_its_penalty() {
        let mut health = Health {
            current: 90,
            max: 100,
        };
        let mut penalties = StatPenalties::default();
        penalties.apply(100, false);
        assert_eq!(penalties.slots(), &[20; PENALTY_SLOTS]);

        treat(&mut health, &mut penalties, 25, 100).expect("treats");
        assert_eq!(health.current, 100);
        assert_eq!(penalties.slots(), &[0; PENALTY_SLOTS]);
    }
}
