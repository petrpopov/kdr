//! `StandartLeveluper`: распределение очков характеристик в окне персонажа.
//!
//! Контракты: `docs/audit/2026-09-11-recon-contracts.md` §3 и
//! `docs/audit/recon-stats-experience-and-events.md` §1.4/§3.1. Здесь ЧИСТАЯ половина: порядок
//! восьми характеристик, предикат пределов `5899B0`, остаток `589CC0`; сценовая (временные
//! прибавки, показ, применение `589840`) — в [`crate::level::scene`] (читает
//! `crate::level::scene::PopulationPlacement`).
//!
//! # Устройство оригинала
//!
//! * **Хранилище**: восемь временных прибавок `this+12..this+40`: **сила, ловкость, реакция,
//!   точность, интеллект, механика, зрение, HP** (`{ПСК}` деструктора полей и `sub_58AD60`; порядок
//!   доказан именами ключей потолков);
//! * **Показ** (`sub_589D00` слева / `sub_589BE0` справа): канал A (действующее) или B
//!   (база/максимум) **плюс временная прибавка**. A живёт (импланты, раны, прокачка), B — максимум
//!   (прокачка, без бонусов снаряжения);
//! * **Остаток** (`sub_589CC0`): `free_points` блока A минус сумма восьми временных;
//! * **Мутаторы** (`sub_58A310` / `sub_589AF0`): временная ± 1, событие `9`; ПРОВЕРОК нет, они в
//!   `sub_58B1B0`: minus при ненулевой прибавке; plus при остатке > 0 И [`can_raise`];
//! * **Применение** (`sub_589840`, через привязку героя `sub_58AA00`): временные в блоки B и каналы
//!   A, сумма списывается из `free_points`; покупка HP поднимает ТЕКУЩЕЕ HP, только если оно было
//!   полным. Закрытие окна (Esc `58A060`, кнопка `58A030`) и смена героя (`58A140`) идут через
//!   `sub_58AA00`, значит применяют; деструктор `sub_5897B0` — нет.
//!
//! # Потолки: константы образа, НЕ ключи данных
//!
//! Пять потолков грузит `sub_531020` из `Scripts/pol/unit_inv.txt` (`dexterity_max`,
//! `strength+dexterity_max`, `strength+wisdom_max`, `strength+accuracy_max`, `accuracy+drive_max`);
//! зрение 120 — константа `5899B0` (case 6). Пороги — **дефолты образа** (`0x703E90`=100,
//! `0x703E94`=180, `0x703E98`=200, `0x703E9C`=160, `0x703EA0`=200;
//! `docs/audit/2026-09-11-recon-evidence.json`, constants[0..4]).
//!
//! Пять потолков берутся из `unit_inv.txt` ([`Ceilings::from_inv`]); значения образа — запасные.
//! Все сравнения СТРОГИЕ `<`, «до увеличения» (на B + текущие временные, до прибавления
//! единицы).

/// Индекс временной прибавки «сила».
pub const STRENGTH: usize = 0;
/// Индекс «ловкость».
pub const DEXTERITY: usize = 1;
/// Индекс «реакция»: предела нет (`case 2: return 1`).
pub const REACTION: usize = 2;
/// Индекс «точность».
pub const ACCURACY: usize = 3;
/// Индекс «интеллект» (в терминологии `5899B0` «мудрость», wisdom).
pub const WISDOM: usize = 4;
/// Индекс «механика» (в терминологии `5899B0` «вождение», drive).
pub const MECHANICS: usize = 5;
/// Индекс «зрение».
pub const SIGHT: usize = 6;
/// Индекс «HP»: предела нет (`case 7: return 1`).
pub const HEALTH: usize = 7;

/// Восемь повышаемых характеристик: размер массива временных прибавок.
pub const TRAIT_COUNT: usize = 8;

/// Пять потолков `dword_703E90..A0`: читает `sub_531020` из `unit_inv.txt` ([`crate::logic::unit_inv::UnitInv`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ceilings {
    /// `dword_703E90`: одиночный потолок ловкости.
    pub dexterity: i32,
    /// `dword_703E94`: потолок пары сила+ловкость.
    pub strength_dexterity: i32,
    /// `dword_703E98`: потолок пары сила+интеллект.
    pub strength_wisdom: i32,
    /// `dword_703E9C`: потолок пары сила+точность.
    pub strength_accuracy: i32,
    /// `dword_703EA0`: потолок пары точность+механика.
    pub accuracy_mechanics: i32,
}

impl Ceilings {
    /// Значения образа exe: запасные, если файла `unit_inv` нет.
    pub const IMAGE: Ceilings = Ceilings {
        dexterity: crate::logic::unit_inv::DEXTERITY_MAX_DEFAULT,
        strength_dexterity: crate::logic::unit_inv::STRENGTH_DEXTERITY_MAX_DEFAULT,
        strength_wisdom: crate::logic::unit_inv::STRENGTH_WISDOM_MAX_DEFAULT,
        strength_accuracy: crate::logic::unit_inv::STRENGTH_ACCURACY_MAX_DEFAULT,
        accuracy_mechanics: crate::logic::unit_inv::ACCURACY_DRIVE_MAX_DEFAULT,
    };

    /// Потолки из загруженного `unit_inv.txt`.
    #[must_use]
    pub fn from_inv(inv: &crate::logic::unit_inv::UnitInv) -> Ceilings {
        Ceilings {
            dexterity: inv.dexterity_max,
            strength_dexterity: inv.strength_dexterity_max,
            strength_wisdom: inv.strength_wisdom_max,
            strength_accuracy: inv.strength_accuracy_max,
            accuracy_mechanics: inv.accuracy_drive_max,
        }
    }
}

/// Жёсткая константа `5899B0` case 6: потолок зрения (в данных ключа нет).
pub const SIGHT_CEILING: i32 = 120;

/// ≙ `sub_5899B0`: «можно ли поднять характеристику `index` ещё на единицу».
///
/// `b_plus_temps` — восемь ЗНАЧЕНИЙ БЛОКА B ПЛЮС текущие временные прибавки (`sub_589BE0` + `this[12+4i]`): предикат оригинала читает слот 4 менеджера (B + временные), не действующие каналы A. Таблица условий — контракт §3; ветка `default:` возвращает 0.
#[must_use]
pub fn can_raise(b_plus_temps: &[i32; TRAIT_COUNT], index: usize, ceilings: &Ceilings) -> bool {
    let b = b_plus_temps;
    match index {
        // `sub_58A410` && `sub_58A3B0` && `sub_58A3E0`: все пары со силой.
        STRENGTH => {
            b[STRENGTH] + b[WISDOM] < ceilings.strength_wisdom
                && b[STRENGTH] + b[ACCURACY] < ceilings.strength_accuracy
                && b[STRENGTH] + b[DEXTERITY] < ceilings.strength_dexterity
        }
        // Одиночный потолок ловкости && пара с силой.
        DEXTERITY => {
            b[DEXTERITY] < ceilings.dexterity
                && b[STRENGTH] + b[DEXTERITY] < ceilings.strength_dexterity
        }
        REACTION => true,
        // `sub_58A3B0` && `sub_58A380`.
        ACCURACY => {
            b[STRENGTH] + b[ACCURACY] < ceilings.strength_accuracy
                && b[ACCURACY] + b[MECHANICS] < ceilings.accuracy_mechanics
        }
        WISDOM => b[STRENGTH] + b[WISDOM] < ceilings.strength_wisdom,
        MECHANICS => b[ACCURACY] + b[MECHANICS] < ceilings.accuracy_mechanics,
        SIGHT => b[SIGHT] < SIGHT_CEILING,
        HEALTH => true,
        _ => false,
    }
}

/// ≙ `sub_589CC0`: остаток очков: `free_points` минус сумма восьми временных прибавок.
///
/// У оригинала зажима нет: сумма временных всегда ≤ free_points, потому что plus гейтится остатком (`sub_58B1B0`), но минус сумме соответствуют отрицательные свободные очки у не-героев; ветка сохранена как есть.
#[must_use]
pub fn free_points(free: i32, temps: &[i32; TRAIT_COUNT]) -> i32 {
    free - temps.iter().sum::<i32>()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KDR: Ceilings = Ceilings {
        dexterity: 100,
        strength_dexterity: 180,
        strength_wisdom: 200,
        strength_accuracy: 160,
        accuracy_mechanics: 200,
    };

    /// Таблица контракта §3 дословно: каждый потолок срабатывает ровно на границе, реакция и HP не ограничены никогда.
    #[test]
    fn the_contract_limit_table_holds_exact() {
        // Сила: все три пары. База 100/100/100: S+W=200 блокирует первым.
        assert!(can_raise(&[159, 20, 0, 0, 40, 0, 0, 0], STRENGTH, &KDR));
        assert!(
            !can_raise(&[160, 20, 0, 0, 40, 0, 0, 0], STRENGTH, &KDR),
            "S+A=160"
        );
        assert!(
            !can_raise(&[100, 20, 0, 0, 100, 0, 0, 0], STRENGTH, &KDR),
            "S+W=200"
        );
        assert!(
            !can_raise(&[100, 80, 0, 0, 40, 0, 0, 0], STRENGTH, &KDR),
            "S+D=180"
        );

        // Ловкость: одиночный потолок и пара с силой.
        assert!(can_raise(&[40, 99, 0, 0, 0, 0, 0, 0], DEXTERITY, &KDR));
        assert!(
            !can_raise(&[40, 100, 0, 0, 0, 0, 0, 0], DEXTERITY, &KDR),
            "D=100"
        );
        assert!(
            !can_raise(&[110, 70, 0, 0, 0, 0, 0, 0], DEXTERITY, &KDR),
            "S+D=180"
        );

        // Реакция и HP: предела нет вовсе.
        assert!(can_raise(
            &[199, 199, 0, 199, 199, 199, 199, 199],
            REACTION,
            &KDR
        ));
        assert!(can_raise(
            &[199, 199, 0, 199, 199, 199, 199, 199],
            HEALTH,
            &KDR
        ));

        // Точность: пара с силой и пара с механикой.
        assert!(can_raise(&[40, 0, 0, 119, 0, 40, 0, 0], ACCURACY, &KDR));
        assert!(
            !can_raise(&[40, 0, 0, 120, 0, 40, 0, 0], ACCURACY, &KDR),
            "S+A=160"
        );
        assert!(
            !can_raise(&[40, 0, 0, 150, 0, 50, 0, 0], ACCURACY, &KDR),
            "A+M=200"
        );

        // Интеллект: пара с силой.
        assert!(can_raise(&[100, 0, 0, 0, 99, 0, 0, 0], WISDOM, &KDR));
        assert!(
            !can_raise(&[100, 0, 0, 0, 100, 0, 0, 0], WISDOM, &KDR),
            "S+W=200"
        );

        // Механика: пара с точностью.
        assert!(can_raise(&[0, 0, 0, 100, 0, 99, 0, 0], MECHANICS, &KDR));
        assert!(
            !can_raise(&[0, 0, 0, 100, 0, 100, 0, 0], MECHANICS, &KDR),
            "A+M=200"
        );

        // Зрение: жёсткие 120.
        assert!(can_raise(&[0, 0, 0, 0, 0, 0, 119, 0], SIGHT, &KDR));
        assert!(
            !can_raise(&[0, 0, 0, 0, 0, 0, 120, 0], SIGHT, &KDR),
            "V=120"
        );

        // Мусорный индекс: default: return 0.
        assert!(!can_raise(&[0; TRAIT_COUNT], 8, &KDR));
        assert!(!can_raise(&[0; TRAIT_COUNT], TRAIT_COUNT + 100, &KDR));
    }

    /// Потолки читаются из переданной таблицы, не из образа: на значениях КДР (190) сила+ловкость 185 поднимается, на значениях образа (180) нет.
    #[test]
    fn the_ceilings_come_from_the_table_not_the_image() {
        let kdr = Ceilings {
            strength_dexterity: 190,
            ..Ceilings::IMAGE
        };
        let b = [100, 85, 0, 0, 0, 0, 0, 0];
        assert!(can_raise(&b, STRENGTH, &kdr));
        assert!(can_raise(&b, DEXTERITY, &kdr));
        assert!(!can_raise(&b, STRENGTH, &Ceilings::IMAGE));
        assert!(!can_raise(&b, DEXTERITY, &Ceilings::IMAGE));
    }

    /// Порядок индексов — контракт §3: сила, ловкость, реакция, точность, интеллект, механика, зрение, HP. Закреплён через условия, различающие пары.
    #[test]
    fn the_trait_order_is_the_contract_order() {
        // Каждое значение стоит на границе своего потолка или под ней: перестановка любых двух
        // индексов меняет хотя бы один ответ. Сила 100, ловкость 100 (D=100), точность 60
        // (S+A=160), интеллект 50 (S+W=150), механика 140 (A+M=200), зрение 120.
        let b = [100, 100, 0, 60, 50, 140, 120, 0];
        let answers = [
            STRENGTH, DEXTERITY, REACTION, ACCURACY, WISDOM, MECHANICS, SIGHT, HEALTH,
        ]
        .map(|index| can_raise(&b, index, &KDR));
        assert_eq!(
            answers,
            [false, false, true, false, true, false, false, true],
            "сила, ловкость, реакция, точность, интеллект, механика, зрение, HP"
        );
    }

    /// `sub_589CC0`: остаток = free − сумма временных, по одному на каждый слот.
    #[test]
    fn free_points_minus_the_sum_of_all_eight_temps() {
        let temps = [1, 0, 2, 0, 3, 0, 4, 5];
        assert_eq!(free_points(15, &temps), 0, "1+2+3+4+5 = 15");
        assert_eq!(free_points(16, &temps), 1);
        assert_eq!(free_points(0, &[0; TRAIT_COUNT]), 0);
    }
}
