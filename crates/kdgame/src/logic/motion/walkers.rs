//! Недошедшие бойцы («Walkers»): таблица «тело → гекс цели», по которой игра доводит бойца, чей
//! заказанный путь оказался длиннее его запаса очков.
//!
//! Таблица живёт в игровой форме (`GameForm + 0x34`, `sub_54F530()+52`), восемь ячеек по 12 байт
//! `{тело, x цели, y цели}` ({ДИЗ `0x568E10`: цикл по `this+8`, шаг 12, до 8}).
//!
//! # Откуда берутся записи
//!
//! ```text
//! EntityMoveManager (vtable 0x693CA0, один статический экземпляр 0x710D8C)
//!   sub_56BB00  наполнение: цель (+8,+12), тело (+20), слово заказа (+4)  -- 1 у клика, 3 у довода
//!   слот 1  sub_568480  путь sub_55C2E0; если слово&1 и ДЛИНА ПУТИ > запаса тела
//!                       (слот 3 стратегии движения = sub_581A90 = MP / mp_per_hex) -> слово |= 4;
//!                       потом sub_5AD870(тело, путь, 0x8FBB)
//!   слот 4  sub_56DAC0  if (тело && слово&4 && слово&1) sub_56CA00(таблица, тело, цель)
//! ```
//!
//! Слот 4 зовут дважды: в начале заказа (`sub_56AE20`, слово ещё без бита 4 -- ничего) и в
//! `sub_570460` при конце действия (путь доигран или оборван) -- вот тут запись и появляется
//! ({ДИЗ `0x56AEBB..0x56AEBE`, `0x570460`}). `sub_56CA00`: тело уже в таблице (сравнение по
//! номеру, `sub_59C750`) -- обновить цель, иначе первая пустая ячейка, а при полной таблице --
//! не записывать.
//!
//! # Откуда стираются
//!
//! `sub_571100` -- наблюдатель таблицы (`vtable 0x6937C0+...`), подписан на тело кодами `1`
//! (тело уничтожено) и `43` (`0x2B`). Код `43` шлёт `ActivityStatusSender` (`sub_5C1130`) при
//! СТАРТЕ любой из шести активностей (движение, стрельба, бросок, поворот, посадка/высадка) с
//! грузом `0`, а при её конце (`sub_5C11D0`) -- с грузом `1`. Стирается всё, кроме
//! `код 43 с грузом 1`: любое новое действие тела обнуляет его запись.
//!
//! # Как доводят
//!
//! `sub_568070(запись)`: тело мертво или запас `== 0` -- ничего (запись остаётся); иначе
//! `sub_56BB00(тело, цель, 3)`, запись стирается, и `sub_56AE20` пускает заказ. Зовут:
//! клавиша `C` по выбранному (`sub_56A420` -> `sub_568180`) и состояние 4 `sub_569F30`
//! (перед передачей хода: первая пригодная запись, ждать конца, снова, пока пригодных нет).
//!
//! # Значок на портрете
//!
//! `sub_570FC0` кладёт бит «тело в таблице» в слово `+0` буфера для `sub_4669B0`, но
//! `sub_4669B0` это слово НЕ читает ({ДИЗ `0x4669B0..0x466B05`}: читаются только `+4`, `+8`,
//! `+C`, `+10`, `+14`, `+1C`), поэтому у стока значка нет. Порт его не рисует.

/// Сколько ячеек в таблице.
pub const SLOTS: usize = 8;

/// Запись таблицы.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Walker {
    /// Номер тела.
    pub body: usize,
    /// Гекс, куда оно шло.
    pub target: usize,
}

/// Таблица недошедших: восемь ячеек, порядок ячеек -- порядок обхода при доводе.
#[derive(Debug, Clone, Default)]
pub struct WalkerTable {
    cells: [Option<Walker>; SLOTS],
}

impl WalkerTable {
    /// Пустая таблица.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cells: [None; SLOTS],
        }
    }

    /// Индекс ячейки с этим телом ≙ `sub_568E10` (`-1` там -- `None` здесь).
    #[must_use]
    pub fn find(&self, body: usize) -> Option<usize> {
        self.cells
            .iter()
            .position(|cell| cell.is_some_and(|walker| walker.body == body))
    }

    /// Цель тела, если оно в таблице.
    #[must_use]
    pub fn target_of(&self, body: usize) -> Option<usize> {
        self.find(body)
            .and_then(|slot| self.cells[slot])
            .map(|walker| walker.target)
    }

    /// Запись `sub_56CA00`: тело уже есть -- только новая цель (ячейка та же); иначе первая
    /// пустая; таблица полна -- записи нет (`false`). `true` -- тело теперь в таблице.
    pub fn add(&mut self, body: usize, target: usize) -> bool {
        if let Some(slot) = self.find(body) {
            self.cells[slot] = Some(Walker { body, target });
            return true;
        }
        match self.cells.iter().position(Option::is_none) {
            Some(slot) => {
                self.cells[slot] = Some(Walker { body, target });
                true
            }
            None => false,
        }
    }

    /// Стирание `sub_571100` / `sub_568070`: ячейка тела освобождается. `true` -- запись была.
    pub fn erase(&mut self, body: usize) -> bool {
        match self.find(body) {
            Some(slot) => {
                self.cells[slot] = None;
                true
            }
            None => false,
        }
    }

    /// Все записи в порядке ячеек.
    pub fn iter(&self) -> impl Iterator<Item = Walker> + '_ {
        self.cells.iter().filter_map(|cell| *cell)
    }

    /// Есть ли хоть одна запись.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(Option::is_none)
    }
}

/// Решение слота 1 `sub_568480` ({ДИЗ `0x568480`}): запомнить ли тело на конец заказа.
/// `route_hexes` -- шагов в построенном пути (`(конец - начало) >> 3`), `budget_hexes` --
/// запас тела ([`crate::logic::movepoints::hex_budget`]). Бит 4 ставится только при бите 1
/// слова (клик и довод), строго при `путь > запас`.
#[must_use]
pub fn route_outruns_budget(route_hexes: usize, budget_hexes: u32) -> bool {
    route_hexes > budget_hexes as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_body_keeps_its_cell_and_takes_the_new_target() {
        let mut table = WalkerTable::new();
        assert!(table.add(5, 100));
        assert!(table.add(7, 200));
        assert!(table.add(5, 300));
        assert_eq!(table.iter().count(), 2);
        assert_eq!(table.find(5), Some(0), "ячейка не сменилась");
        assert_eq!(table.target_of(5), Some(300));
    }

    #[test]
    fn a_ninth_body_is_not_recorded() {
        let mut table = WalkerTable::new();
        for body in 0..SLOTS {
            assert!(table.add(body, body * 10));
        }
        assert!(!table.add(99, 1), "ячеек всего восемь");
        assert_eq!(table.find(99), None);
        // Освободившаяся ячейка достаётся следующему.
        assert!(table.erase(3));
        assert!(table.add(99, 1));
        assert_eq!(table.find(99), Some(3));
    }

    #[test]
    fn erasing_an_absent_body_is_a_no_op() {
        let mut table = WalkerTable::new();
        assert!(!table.erase(1));
        assert!(table.is_empty());
    }

    #[test]
    fn only_a_strictly_longer_route_outruns_the_budget() {
        assert!(!route_outruns_budget(4, 4));
        assert!(route_outruns_budget(5, 4));
        assert!(!route_outruns_budget(0, 0));
        assert!(route_outruns_budget(1, 0));
    }
}
