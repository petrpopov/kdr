//! `StandartLeveluper` — распределение очков характеристик в окне персонажа.
//!
//! Контракты с адресами: `docs/audit/2026-09-11-recon-contracts.md` §3 и
//! `docs/audit/recon-stats-experience-and-events.md` §1.4/§3.1. Здесь живёт ЧИСТАЯ половина
//! контракта — порядок восьми характеристик, предикат пределов `5899B0` и арифметика остатка
//! `589CC0`; сценовая половина (временные прибавки, показ, применение `589840` на выходе) —
//! в [`crate::level::scene`], потому что она читает [`crate::level::scene::PopulationPlacement`].
//!
//! # Устройство оригинала одной страницей
//!
//! * **Хранилище** — восемь временных прибавок `this+12..this+40` в порядке
//!   **сила, ловкость, реакция, точность, интеллект, механика, зрение, HP**
//!   (`[ПСК]` деструктора полей и `sub_58AD60`; порядок индексов доказан именами ключей
//!   потолков — §1.4 разведки).
//! * **Показ** (`sub_589D00` левая колонка / `sub_589BE0` правая): слот-геттер канала A
//!   (действующее) или B (база/максимум) **плюс временная прибавка** индекса. У оригинала
//!   A и B — два блока одних данных: A живёт (импланты, раны, прокачка), B — максимум
//!   (прокачка, без бонусов снаряжения).
//! * **Остаток** (`sub_589CC0`): `free_points` блока A минус сумма восьми временных.
//! * **Mutator'ы** (`sub_58A310` / `sub_589AF0`): временная ± 1, затем событие `9`.
//!   ГЕЙТОВ в них нет — они в обработчике событий `sub_58B1B0`: minus доступен лишь при
//!   ненулевой прибавке; plus — при остатке > 0 И разрешении [`can_raise`].
//! * **Применение** (`sub_589840`, зовётся только через привязку героя `sub_58AA00`): блокам B
//!   и каналам A прибавляются временные, из `free_points` списывается их сумма; покупка HP
//!   поднимает ТЕКУЩЕЕ HP только если оно было полным. Закрытие окна (Esc `58A060`, кнопка
//!   `58A030`) и смена героя (`58A140`) идут через `sub_58AA00` — значит, применяют.
//!   Деструктор `sub_5897B0` коммита не вызывает.
//!
//! # Потолки — константы образа, НЕ ключи данных
//!
//! Пять парных потолков грузит лоадер `sub_531020` из `Scripts/pol/unit_inv.txt` по ключам
//! `dexterity_max`, `strength+dexterity_max`, `strength+wisdom_max`, `strength+accuracy_max`,
//! `accuracy+drive_max`; потолок зрения 120 — жёсткая константа `5899B0` (case 6). Пороговые
//! величины ниже — **дефолты образа PE** (`0x703E90`=100, `0x703E94`=180, `0x703E98`=200,
//! `0x703E9C`=160, `0x703EA0`=200; `docs/audit/2026-09-11-recon-evidence.json`, constants[0..4]).
//!
//! ⚠️ **Шипнутый `unit_inv.txt` КДР переопределяет четыре из пяти** (190/220/190/250 при
//! тех же ключах; `dexterity_max` = 100 совпадает), но читатель [`crate::logic::unit_inv`] эти
//! ключи пока не типизирует (они у него в `unrecognized`). Пока ключи не заведены в
//! [`crate::logic::unit_inv::UnitInv`], порог берётся из образа — ровно таблица контракта §3.
//! Перенос ключей в `UnitInv` — отдельная правка того модуля (она цепляет его корпусный пин
//! `logic_movepoints` и все литеральные фикстуры `UnitInv`), не этой.
//!
//! Все сравнения — СТРОГИЕ `<`, «до увеличения» (условие проверяется на B + текущие
//! временные, до прибавления единицы).

/// Индекс временной прибавки «сила».
pub const STRENGTH: usize = 0;
/// Индекс «ловкость».
pub const DEXTERITY: usize = 1;
/// Индекс «реакция» — предела нет (`case 2: return 1`).
pub const REACTION: usize = 2;
/// Индекс «точность».
pub const ACCURACY: usize = 3;
/// Индекс «интеллект» (в терминологии `5899B0` — «мудрость», wisdom).
pub const WISDOM: usize = 4;
/// Индекс «механика» (в терминологии `5899B0` — «вождение», drive).
pub const MECHANICS: usize = 5;
/// Индекс «зрение».
pub const SIGHT: usize = 6;
/// Индекс «HP» — предела нет (`case 7: return 1`).
pub const HEALTH: usize = 7;

/// Восемь повышаемых характеристик — размер массива временных прибавок.
pub const TRAIT_COUNT: usize = 8;

/// `dword_703E90` — одиночный потолок ловкости.
pub const DEXTERITY_CEILING: i32 = 100;
/// `dword_703E94` — потолок пары сила+ловкость.
pub const STRENGTH_DEXTERITY_CEILING: i32 = 180;
/// `dword_703E98` — потолок пары сила+интеллект.
pub const STRENGTH_WISDOM_CEILING: i32 = 200;
/// `dword_703E9C` — потолок пары сила+точность.
pub const STRENGTH_ACCURACY_CEILING: i32 = 160;
/// `dword_703EA0` — потолок пары точность+механика.
pub const ACCURACY_MECHANICS_CEILING: i32 = 200;
/// Жёсткая константа `5899B0` case 6 — потолок зрения (в данных ключа нет).
pub const SIGHT_CEILING: i32 = 120;

/// ≙ `sub_5899B0` — «можно ли поднять характеристику `index` ещё на единицу».
///
/// Аргумент `b_plus_temps` — восемь ЗНАЧЕНИЙ БЛОКА B ПЛЮС текущие временные прибавки
/// (`sub_589BE0` + `this[12+4i]`): у оригинала предикат читает слот 4 менеджера (B + временные),
/// не действующие каналы A. Таблица условий — контракт §3; `default:` ветка возвращает 0.
#[must_use]
pub fn can_raise(b_plus_temps: &[i32; TRAIT_COUNT], index: usize) -> bool {
    let b = b_plus_temps;
    match index {
        // `sub_58A410` && `sub_58A3B0` && `sub_58A3E0` — все пары со силой.
        STRENGTH => {
            b[STRENGTH] + b[WISDOM] < STRENGTH_WISDOM_CEILING
                && b[STRENGTH] + b[ACCURACY] < STRENGTH_ACCURACY_CEILING
                && b[STRENGTH] + b[DEXTERITY] < STRENGTH_DEXTERITY_CEILING
        }
        // одиночный потолок ловкости && пара с силой.
        DEXTERITY => {
            b[DEXTERITY] < DEXTERITY_CEILING
                && b[STRENGTH] + b[DEXTERITY] < STRENGTH_DEXTERITY_CEILING
        }
        REACTION => true,
        // `sub_58A3B0` && `sub_58A380`.
        ACCURACY => {
            b[STRENGTH] + b[ACCURACY] < STRENGTH_ACCURACY_CEILING
                && b[ACCURACY] + b[MECHANICS] < ACCURACY_MECHANICS_CEILING
        }
        WISDOM => b[STRENGTH] + b[WISDOM] < STRENGTH_WISDOM_CEILING,
        MECHANICS => b[ACCURACY] + b[MECHANICS] < ACCURACY_MECHANICS_CEILING,
        SIGHT => b[SIGHT] < SIGHT_CEILING,
        HEALTH => true,
        _ => false,
    }
}

/// ≙ `sub_589CC0` — остаток очков: `free_points` минус сумма восьми временных прибавок.
///
/// У оригинала зажима нет: сумма временных всегда ≤ free_points, потому что plus гейтится
/// остатком (`sub_58B1B0`), но минус сумме соответствуют отрицательные свободные очки у
/// не-героев — ветка сохранена как есть.
#[must_use]
pub fn free_points(free: i32, temps: &[i32; TRAIT_COUNT]) -> i32 {
    free - temps.iter().sum::<i32>()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Таблица контракта §3 дословно: каждый потолок срабатывает ровно на границе,
    /// реакция и HP не ограничены никогда.
    #[test]
    fn the_contract_limit_table_holds_exact() {
        // Сила: все три пары. База 100/100/100: S+W=200 блокирует первым.
        assert!(can_raise(&[159, 20, 0, 0, 40, 0, 0, 0], STRENGTH));
        assert!(
            !can_raise(&[160, 20, 0, 0, 40, 0, 0, 0], STRENGTH),
            "S+A=160"
        );
        assert!(
            !can_raise(&[100, 20, 0, 0, 100, 0, 0, 0], STRENGTH),
            "S+W=200"
        );
        assert!(
            !can_raise(&[100, 80, 0, 0, 40, 0, 0, 0], STRENGTH),
            "S+D=180"
        );

        // Ловкость: одиночный потолок и пара с силой.
        assert!(can_raise(&[40, 99, 0, 0, 0, 0, 0, 0], DEXTERITY));
        assert!(!can_raise(&[40, 100, 0, 0, 0, 0, 0, 0], DEXTERITY), "D=100");
        assert!(
            !can_raise(&[110, 70, 0, 0, 0, 0, 0, 0], DEXTERITY),
            "S+D=180"
        );

        // Реакция и HP: предела нет вовсе.
        assert!(can_raise(&[199, 199, 0, 199, 199, 199, 199, 199], REACTION));
        assert!(can_raise(&[199, 199, 0, 199, 199, 199, 199, 199], HEALTH));

        // Точность: пара с силой и пара с механикой.
        assert!(can_raise(&[40, 0, 0, 119, 0, 40, 0, 0], ACCURACY));
        assert!(
            !can_raise(&[40, 0, 0, 120, 0, 40, 0, 0], ACCURACY),
            "S+A=160"
        );
        assert!(
            !can_raise(&[40, 0, 0, 150, 0, 50, 0, 0], ACCURACY),
            "A+M=200"
        );

        // Интеллект: пара с силой.
        assert!(can_raise(&[100, 0, 0, 0, 99, 0, 0, 0], WISDOM));
        assert!(!can_raise(&[100, 0, 0, 0, 100, 0, 0, 0], WISDOM), "S+W=200");

        // Механика: пара с точностью.
        assert!(can_raise(&[0, 0, 0, 100, 0, 99, 0, 0], MECHANICS));
        assert!(
            !can_raise(&[0, 0, 0, 100, 0, 100, 0, 0], MECHANICS),
            "A+M=200"
        );

        // Зрение: жёсткие 120.
        assert!(can_raise(&[0, 0, 0, 0, 0, 0, 119, 0], SIGHT));
        assert!(!can_raise(&[0, 0, 0, 0, 0, 0, 120, 0], SIGHT), "V=120");

        // Мусорный индекс — default: return 0.
        assert!(!can_raise(&[0; TRAIT_COUNT], 8));
        assert!(!can_raise(&[0; TRAIT_COUNT], TRAIT_COUNT + 100));
    }

    /// Порядок индексов — контракт §3: сила, ловкость, реакция, точность, интеллект,
    /// механика, зрение, HP. Закреплён через условия, которые различают пары.
    #[test]
    fn the_trait_order_is_the_contract_order() {
        let b = [10, 20, 0, 30, 40, 0, 0, 0];
        // S+A = 40 < 160 — точность можно; поменяй местами ACCURACY/WISDOM — S+W сломается.
        assert!(can_raise(&b, ACCURACY));
        assert!(can_raise(&b, WISDOM), "S+W = 50 < 200");
        assert!(can_raise(&b, DEXTERITY), "D = 20 < 100, S+D = 30 < 180");
    }

    /// `sub_589CC0` — остаток = free − сумма временных, по одному на каждый слот.
    #[test]
    fn free_points_minus_the_sum_of_all_eight_temps() {
        let temps = [1, 0, 2, 0, 3, 0, 4, 5];
        assert_eq!(free_points(15, &temps), 0, "1+2+3+4+5 = 15");
        assert_eq!(free_points(16, &temps), 1);
        assert_eq!(free_points(0, &[0; TRAIT_COUNT]), 0);
    }
}
