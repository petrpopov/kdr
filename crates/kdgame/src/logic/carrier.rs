//! Носитель и пассажиры — веха `R`, задача `N2`: стратегия экипажа `UsualCrewStrategy`.
//!
//! `[ДАН]` `_vtables/vtable_StrategyDetail__UsualCrewStrategy.c` — пять занятых слотов:
//!
//! | слот | адрес | что |
//! |---|---|---|
//! | 3 | `sub_5804D0` | можно ли посадить |
//! | 4 | `sub_581EC0` | посадить |
//! | 5 | `sub_5814D0` | высадить одного |
//! | 7 | `sub_581920` | сколько в экипаже |
//! | 8 | `sub_5816E0` | кто за рулём |
//!
//! Полей у объекта ровно три, и два последних читают слоты 7 и 8 буквально:
//!
//! ```text
//! [ДИЗ 0x581920]  mov eax, [ecx + 8]; ret 4     -- слот 7: счётчик экипажа
//! [ДИЗ 0x5816E0]  mov eax, [ecx + 4]; ret 4     -- слот 8: сущность за рулём
//! ```
//!
//! # ⛔ Четыре несущих свойства, каждое отсекает «очевидную» реализацию
//!
//! ## 1. Предела вместимости ВНУТРИ посадки нет ни одного сравнения
//!
//! `[ДИЗ 0x581EC0..0x581F8A]` — в теле слота 4 нет ни одного `cmp` со счётчиком. Предел проверяет
//! слот 3, ДО посадки:
//!
//! ```text
//! 0x580515  call 0x4714e0        ; вместимость прототипа, +0x5C
//! 0x580525  call 0x515ef0        ; текущее число экипажа
//! 0x58052a  cmp  esi, eax        ; вместимость против экипажа
//! 0x58052c  jle  0x580536        ; вместимость <= экипажа -> НЕЛЬЗЯ
//! ```
//!
//! ⇒ здесь это [`can_board`] и [`CrewStrategy::board`], две РАЗНЫЕ двери. Реализация, которая
//! сверяет вместимость при посадке, — дефект: `sub_598770` и `sub_5824F0` зовут слоты 5 и 4 мимо
//! слота 3, и лишняя проверка молча меняла бы их поведение.
//!
//! ⚠️ `sub_5804D0` вообще не читает `ecx`: приёмник объявлен, но не используется ни одной
//! инструкцией. Оттого [`can_board`] — свободная функция, а не метод.
//!
//! ## 2. Ничейный носитель НАСЛЕДУЕТ сторону первого севшего, и отдаёт её последним вышедшим
//!
//! ```text
//! 0x581ed1  call 0x516670        ; младший байт НОСИТЕЛЯ
//! 0x581ed9  cmp  eax, 1          ; ⚠️ сравнение С ЕДИНИЦЕЙ, а не проверка бита
//! 0x581edc  jne  0x581ef6
//! 0x581ede  push 1 / call 0x515a30   ; снять байт 1
//! 0x581ee9  call 0x516670        ; ...младший байт ПАССАЖИРА
//! 0x581ef1  call 0x518f80        ; ...и поставить его носителю
//! ```
//!
//! Зеркало — в слоте 5, и оно стоит ПОД УСЛОВИЕМ «экипаж опустел»:
//!
//! ```text
//! 0x5814e1  dec  dword ptr [edi + 8]   ; счётчик экипажа
//! 0x5814e4  jne  0x5814ff              ; ...не ноль -- сторону носителя не трогать
//! 0x5814e9  call 0x516670              ; младший байт ВЫШЕДШЕГО
//! 0x5814f1  call 0x515a30              ; снять его у носителя
//! 0x5814fa  call 0x518f80(1)           ; и вернуть носителю «ничьё»
//! ```
//!
//! ⇒ [`Boarding::carrier_takes_side`] и [`Unboarding::carrier_loses_side`]. Это единственный
//! способ технике оказаться под маской `0x0A` или `4`, не будучи расставленной такой.
//!
//! ## 3. Порог водителя сравнивается ЗЕРКАЛЬНО псевдокоду
//!
//! ```text
//! 0x581f0c  call 0x5165a0        ; НАВЫК пассажира   (объект контекста, +0x38)
//! 0x581f1c  call 0x5165b0        ; ПОРОГ носителя    (прототип,        +0x60)
//! 0x581f21  cmp  eax, esi        ; порог против навыка
//! 0x581f26  jg   0x581f2b        ; порог > навыка -> НЕ водитель
//! 0x581f28  mov  [esi + 4], ebx  ; иначе за руль
//! ```
//!
//! То же сравнение вторым экземпляром в слоте 5 `[ДИЗ 0x5815C8: cmp eax, esi; 0x5815CA: jle]` —
//! там `jle` берёт ветку «за руль», то есть условие ровно то же: **`порог <= навык`**.
//! ⇒ [`takes_the_wheel`], и обе стороны зовут её.
//!
//! ## 4. Счётчик растёт БЕЗУСЛОВНО, а место водителя занимается только пустым
//!
//! `[ДИЗ 0x581EF6: cmp dword ptr [esi + 4], 0; 0x581EFA: jne 0x581f2b]` — весь выбор водителя
//! пропускается, если за рулём уже кто-то есть; `[ДИЗ 0x581F2B: inc dword ptr [esi + 8]]` стоит
//! ПОСЛЕ места, куда прыгает этот `jne`, то есть считается всякий севший.
//!
//! # Навык пассажира
//!
//! ⭐ **KDR-30 (2026-09-08): навык вождения = колонка `mechanics` строки `people.txt`.**
//! `sub_5165A0` читает `+0x38` статора `[[пассажир+0x18]+0x4C]`, инициализатор `sub_511DF0`
//! кладёт туда `mechanics` (`[ДИЗ 0x511EDA] a1[14] = v4[22]`, dword 22 `HumanInfo` = байт
//! `+0x58`, загрузчик `sub_5193A0`: mechanics → a1+88). `[ДАН]` 0..120, ненулевой у 68 из 166
//! строк: jerom 120, big_bob 80, moru 45. Разведка —
//! `docs/audit/2026-09-08-kdr25-kdr30-31-driver-shipment.md`. Навык остаётся АРГУМЕНТОМ:
//! сцена подаёт `PopulationPlacement::mechanics` (`None` = не человек — машина, торговец).

/// Ключ `str_res.txt`, которым `sub_56BB00` отвечает на щелчок по машине.
///
/// `[ДИЗ 0x56BC83: push 0x693cbc]`, и по этому адресу в образе лежит строка `gf_no_driver`
/// (прочитана из PE). `[ДАН]` `Scripts/Logic/str_res.txt:80` — `%s: нет водителя!`.
pub const NO_DRIVER_KEY: &str = "gf_no_driver";

/// ⭐ **`N2.3` ≙ `sub_55C0D0`: свободные клетки вокруг габарита — места высадки.**
///
/// Оболочка габарита — [`super::hex::size_shell`] (там же развилка по `прототип+0x30`); для каждой
/// её клетки перебираются шесть соседей, `[ДИЗ 0x55C583..0x55C657]`:
///
/// ```text
/// 0x55c594  mov edx, [eax*8 + 0x703fb0]   ; та же таблица смещений, что у хождения
/// 0x55c5d2  test eax,eax / js             ; nx >= 0
/// 0x55c5d9  cmp eax, [ebx+4] / jge        ; nx <  ширина
/// 0x55c5dd  test edx,edx / js             ; ny >= 0
/// 0x55c5e1  cmp edx, [ebx+8] / jge        ; ny <  высота
/// 0x55c5e9  cmp dword [eax+0x30], 0 / jne ; клетка-СОСЕД ничем не занята
/// 0x55c607  cmp dword [ecx+eax*4+0x14], 0x50 / jge ; стоимость выхода < 80
/// 0x55c621  mov [eax], ecx / mov [eax+4], edx      ; ...и пара дописывается в вектор
/// 0x55c643  mov dword [eax+0xc], 0xfffffffe        ; пометка -2
/// ```
///
/// ⛔ **Повторы НЕ отсеиваются, и это проверено, а не предположено.** Пометка `-2` в теле
/// `sub_55C560` только ПИШЕТСЯ (`0x55C643`) и не читается ни одной инструкцией, а стоимость
/// (`+0x14 + 4*i`) берётся у клетки-ИСТОЧНИКА, не у соседа. ⇒ клетка, соседняя сразу с двумя
/// клетками габарита, попадает в список ДВАЖДЫ и вдвое вероятнее достаётся высаживаемому
/// (`sub_598770` тянет из списка равномерным `sub_510C20`). Реализация с «уникальными» клетками
/// поменяла бы распределение молча.
///
/// `occupied` — «занята ли клетка кем-то» по номеру гекса, ровно поле `запись+48`.
#[must_use]
pub fn drop_cells(
    grid: &super::grid::Grid,
    occupied: &[bool],
    hex: usize,
    rings: usize,
) -> Vec<usize> {
    let Some((x, y)) = grid.coords(hex) else {
        return Vec::new();
    };
    let mut cells = Vec::new();
    for (sx, sy) in super::hex::size_shell(x, y, rings) {
        let Some(source) = grid.index(sx, sy) else {
            continue;
        };
        let Some(source_hex) = grid.hexes.get(source) else {
            continue;
        };
        for dir in 0..super::grid::EDGES {
            let Some((nx, ny)) = super::hex::neighbour(sx, sy, dir) else {
                continue;
            };
            let Some(neighbour) = grid.index(nx, ny) else {
                continue;
            };
            if occupied.get(neighbour).copied().unwrap_or(true) {
                continue;
            }
            if !super::hex::edge_passable(source_hex, dir) {
                continue;
            }
            cells.push(neighbour);
        }
    }
    cells
}

/// ⭐ Слот 3 `sub_5804D0` — «можно ли посадить `passenger` в `carrier`».
///
/// Три условия подряд, в порядке инструкций `[ДИЗ 0x5804D0..0x58052C]`:
///
/// 1. `sub_515EE0(контекст пассажира) != 0` → нельзя (уже в ком-то сидит);
/// 2. младший байт носителя равен `1` ЛИБО совпадает с младшим байтом пассажира;
/// 3. вместимость прототипа СТРОГО БОЛЬШЕ текущего числа экипажа.
///
/// ⚠️ Приёмника (`ecx`, сама стратегия) функция не читает ни одной инструкцией — см. свойство 1
/// в доке модуля.
#[must_use]
pub fn can_board(
    already_seated: bool,
    carrier_team: u8,
    passenger_team: u8,
    capacity: i32,
    crew: u32,
) -> bool {
    if already_seated {
        return false;
    }
    // `[ДИЗ 0x5804F2: cmp eax, 1; 0x5804F5: je 0x58050c]` — единица пропускает сверку сторон
    // целиком, потому что ничейный носитель сторону всё равно унаследует (свойство 2).
    if carrier_team != super::registry::TEAM_CREATED && carrier_team != passenger_team {
        return false;
    }
    // `[ДИЗ 0x58052A: cmp esi, eax; 0x58052C: jle]` — СТРОГО больше, а не «не меньше».
    capacity > i32::try_from(crew).unwrap_or(i32::MAX)
}

/// ⭐ «Садится ли этот пассажир за руль» — общая половина слотов 4 и 5, свойство 3 в доке модуля.
///
/// `skill` — `None`, когда навык пассажира порту неизвестен (см. «Чего здесь нет»): тогда за руль
/// не садится никто, и это отказ по незнанию, а не по замеру.
#[must_use]
pub fn takes_the_wheel(threshold: i32, skill: Option<i32>) -> bool {
    // `порог <= навык`. Зеркально псевдокоду и одинаково в обоих слотах.
    skill.is_some_and(|skill| threshold <= skill)
}

/// Что посадка сделала сверх самой стратегии — работа, которая у оригинала лежит в том же слоте 4,
/// но правит НЕ поля стратегии.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Boarding {
    /// Носитель был ничейным (`сторона == 1`) и принял сторону севшего —
    /// `[ДИЗ 0x581ED9..0x581EF1]`.
    pub carrier_takes_side: bool,
    /// Севший занял пустое место водителя — `[ДИЗ 0x581F28: mov [esi + 4], ebx]`.
    pub became_driver: bool,
}

/// Что высадка сделала сверх самой стратегии.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Unboarding {
    /// Экипаж опустел, и носитель вернулся в «ничьё» — `[ДИЗ 0x5814E4: jne 0x5814ff]`.
    pub carrier_loses_side: bool,
    /// Место водителя освободилось: вышел ровно тот, кто за рулём сидел
    /// (`[ДИЗ 0x581515: cmp esi, eax]` — сверка НОМЕРОВ через `sub_59C750` с обеих сторон).
    pub driver_seat_vacated: bool,
    /// Сколько осталось в экипаже после `dec`.
    pub crew_left: u32,
}

/// ⭐ `StrategyDetail::UsualCrewStrategy` — три поля объекта и ничего больше.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CrewStrategy {
    /// `+4` — сущность за рулём, `[ДИЗ 0x5816E0]`.
    driver: Option<usize>,
    /// `+8` — счётчик экипажа, `[ДИЗ 0x581920]`.
    crew: u32,
}

impl CrewStrategy {
    /// Свежая стратегия: за рулём никого, экипаж пуст.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            driver: None,
            crew: 0,
        }
    }

    /// Слот 7 `sub_581920` — `[стратегия+8]`.
    #[must_use]
    pub const fn count(&self) -> u32 {
        self.crew
    }

    /// Слот 8 `sub_5816E0` — `[стратегия+4]`.
    #[must_use]
    pub const fn driver(&self) -> Option<usize> {
        self.driver
    }

    /// ⭐ KDR-147 P9 волна 2: восстановить стратегию из сейва с сохранённым счётчиком
    /// экипажа ([`crate::logic::saves::SaveBody::crew_count`]; проект
    /// `docs/superpowers/specs/2026-09-20-saves-design.md` §2.3 «носители»). За рулём — никто:
    /// кто именно был водителем, сейв не различает (списка пассажиров у стратегии нет, только
    /// счётчик и водитель), и на пустом водительском месте ровно тот же ленивый поиск
    /// `needs_a_new_driver`, что у оригинала после высадки водителя.
    #[doc(hidden)]
    #[must_use]
    pub const fn restore(count: u32) -> Self {
        Self {
            driver: None,
            crew: count,
        }
    }

    /// ⭐ Слот 4 `sub_581EC0` — ПОСАДКА, та её часть, что правит стратегию.
    ///
    /// `carrier_is_unowned` — младший байт носителя равен `1` (`[ДИЗ 0x581ED9: cmp eax, 1]`);
    /// `threshold` — `прототип носителя+0x60`; `skill` — навык пассажира (см. док модуля).
    ///
    /// ⛔ Вместимости здесь НЕТ ни одним сравнением — свойство 1. Счётчик растёт безусловно —
    /// свойство 4.
    pub fn board(
        &mut self,
        passenger: usize,
        carrier_is_unowned: bool,
        threshold: i32,
        skill: Option<i32>,
    ) -> Boarding {
        let mut done = Boarding {
            carrier_takes_side: carrier_is_unowned,
            became_driver: false,
        };
        // `[ДИЗ 0x581EF6]` весь выбор водителя пропускается при занятом месте.
        if self.driver.is_none() && takes_the_wheel(threshold, skill) {
            self.driver = Some(passenger);
            done.became_driver = true;
        }
        // `[ДИЗ 0x581F2B: inc dword ptr [esi + 8]]` — безусловно.
        self.crew += 1;
        done
    }

    /// ⭐ Слот 5 `sub_5814D0` — ВЫСАДКА одного, та её часть, что правит стратегию.
    ///
    /// Порядок инструкций несущий: сначала `dec` (`[ДИЗ 0x5814E1]`), и только по его результату
    /// решается судьба стороны носителя; место водителя освобождается ПОСЛЕ, отдельным сравнением
    /// номеров.
    ///
    /// ⚠️ `dec` идёт даже у пустого экипажа — у оригинала счётчик уходит в минус. Здесь он
    /// насыщается нулём, потому что тип беззнаковый; наблюдаемой разницы нет: единственный
    /// вызывающий, крутящийся по счётчику (`sub_598770`), останавливается на нуле, а до `dec`
    /// пустого экипажа он не доходит вовсе.
    pub fn unboard(&mut self, passenger: usize) -> Unboarding {
        self.crew = self.crew.saturating_sub(1);
        let mut done = Unboarding {
            carrier_loses_side: self.crew == 0,
            driver_seat_vacated: false,
            crew_left: self.crew,
        };
        if self.driver == Some(passenger) {
            self.driver = None;
            done.driver_seat_vacated = true;
        }
        done
    }

    /// ⭐ Хвост слота 5: посадить за руль найденного обходом кандидата
    /// (`[ДИЗ 0x5815D9: mov dword ptr [eax + 4], edi]`).
    ///
    /// Сам обход живёт у того, у кого есть реестр, — `[ДИЗ 0x581545]` `(0x100, 0xFF, 0x3B0000)`;
    /// сюда приходит уже выбранный номер.
    pub fn seat_driver(&mut self, candidate: usize) {
        self.driver = Some(candidate);
    }

    /// Нужен ли вообще поиск нового водителя — `[ДИЗ 0x581531..0x58153F]`:
    ///
    /// ```text
    /// 0x581531  cmp dword ptr [edi + 8], 0 ; jle 0x5815dc   ; экипаж пуст -- искать некого
    /// 0x58153b  cmp dword ptr [edi + 4], 0 ; jne 0x5815dc   ; за рулём уже кто-то -- не искать
    /// ```
    #[must_use]
    pub const fn needs_a_new_driver(&self) -> bool {
        self.crew > 0 && self.driver.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Grid, Hex};
    use crate::logic::registry::{TEAM_CREATED, TEAM_ENEMY, TEAM_PLAYER_SQUAD};

    // -- `sub_55C0D0` / `sub_55C560`: клетки высадки ------------------------------------------

    /// Ровное поле `w × h`, все шесть рёбер каждой клетки проходимы (стоимость `0`).
    fn field(width: usize, height: usize) -> Grid {
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes: (0..width * height)
                .map(|_| Hex {
                    center: [0.0, 0.0, 0.0],
                    costs: [0; 6],
                    property: None,
                })
                .collect(),
            properties: Vec::new(),
        }
    }

    /// ⭐ **Человек (габарит `0`): кандидаты — шесть соседей ЕГО СОБСТВЕННОЙ клетки, и занятые
    /// среди них отброшены.**
    ///
    /// ⛔ КРАСНЕЕТ на перевёрнутом смысле массива занятости — ровно на том дефекте, что был здесь
    /// до правки (`scene.rs` подавал «пуста ли клетка» вместо «занята ли»): выдача стала бы
    /// дополнением этой, то есть высадка ставила бы людей на занятые клетки и в габарит носителя.
    #[test]
    fn the_occupancy_flag_means_occupied_and_such_cells_are_dropped() {
        let grid = field(5, 5);
        let here = grid.index(2, 2).expect("клетка есть");
        let mut occupied = vec![false; grid.hexes.len()];
        let all = drop_cells(&grid, &occupied, here, 0);
        assert_eq!(
            all.len(),
            6,
            "у клетки в середине поля шесть соседей: {all:?}"
        );
        assert!(
            !all.contains(&here),
            "своя клетка соседом себе не бывает: {all:?}"
        );

        // Занимаем ровно двоих соседей — они обязаны исчезнуть, остальные остаться.
        occupied[all[0]] = true;
        occupied[all[3]] = true;
        let left = drop_cells(&grid, &occupied, here, 0);
        assert_eq!(left.len(), 4, "занятые клетки не отброшены: {left:?}");
        assert!(!left.contains(&all[0]) && !left.contains(&all[3]));
        // ...и это НЕ дополнение: оставшиеся четыре — те же, что были свободны.
        for cell in &left {
            assert!(all.contains(cell), "в выдачу попала клетка не из соседей");
        }
    }

    /// ⭐ **Стоимость выхода `>= 80` отбрасывает соседа, и берётся она у клетки-ИСТОЧНИКА**
    /// (`[ДИЗ 0x55C607: cmp dword ptr [ecx + eax*4 + 0x14], 0x50; jge]`).
    ///
    /// ⛔ КРАСНЕЕТ и на «`> 80`» (тогда стена ровно в `80` пропускалась бы), и на чтении стоимости
    /// у СОСЕДА вместо источника.
    #[test]
    fn an_edge_that_costs_eighty_or_more_drops_that_neighbour() {
        let mut grid = field(5, 5);
        let here = grid.index(2, 2).expect("клетка есть");
        let occupied = vec![false; grid.hexes.len()];
        assert_eq!(drop_cells(&grid, &occupied, here, 0).len(), 6);

        // Ровно порог: 80 уже стена.
        grid.hexes[here].costs[0] = 80;
        assert_eq!(
            drop_cells(&grid, &occupied, here, 0).len(),
            5,
            "стоимость ровно 80 пропущена: сравнение не `>=`"
        );
        // На единицу меньше — проходимо.
        grid.hexes[here].costs[0] = 79;
        assert_eq!(drop_cells(&grid, &occupied, here, 0).len(), 6);
        // Стоимость у СОСЕДА на выдачу не влияет: она читается у источника.
        let neighbour = drop_cells(&grid, &occupied, here, 0)[0];
        grid.hexes[neighbour].costs = [100; 6];
        assert_eq!(
            drop_cells(&grid, &occupied, here, 0).len(),
            6,
            "стоимость прочитана у соседа, а не у клетки-источника"
        );
    }

    /// ⭐ Край поля: соседи за границей просто выпадают (`[ДИЗ 0x55C5D2..0x55C5E4]` — четыре
    /// сравнения с шириной и высотой), функция не паникует и не заворачивает координаты.
    #[test]
    fn neighbours_outside_the_field_are_dropped_not_wrapped() {
        let grid = field(4, 4);
        let occupied = vec![false; grid.hexes.len()];
        let corner = grid.index(0, 0).expect("угол есть");
        let cells = drop_cells(&grid, &occupied, corner, 0);
        assert!(cells.len() < 6, "у угла шесть соседей: границы потеряны");
        assert!(!cells.is_empty(), "у угла не осталось ни одного соседа");
        for cell in cells {
            let (x, y) = grid.coords(cell).expect("клетка внутри поля");
            assert!(x < grid.width && y < grid.height);
        }
        // Номер клетки вне сетки — пустая выдача, а не паника.
        assert!(drop_cells(&grid, &occupied, grid.hexes.len(), 0).is_empty());
    }

    /// ⭐ **Повторы НЕ отсеиваются, и это верность.** Пометка `-2` в `sub_55C560` пишется
    /// (`[ДИЗ 0x55C643]`) и не читается ни одной инструкцией ⇒ клетка, соседняя сразу с двумя
    /// клетками габарита, лежит в списке дважды и вдвое вероятнее достаётся высаживаемому.
    ///
    /// ⛔ КРАСНЕЕТ на реализации с `dedup`/`HashSet`: длина выдачи упала бы, а распределение
    /// жребия в `sub_598770` изменилось бы молча.
    #[test]
    fn a_cell_next_to_two_footprint_cells_is_listed_twice() {
        let grid = field(9, 9);
        let here = grid.index(4, 4).expect("клетка есть");
        let occupied = vec![false; grid.hexes.len()];
        // Средний габарит: шесть клеток первого кольца, у каждой по шесть соседей.
        let cells = drop_cells(&grid, &occupied, here, 1);
        assert_eq!(cells.len(), 36, "шесть клеток кольца по шесть соседей");
        let mut unique = cells.clone();
        unique.sort_unstable();
        unique.dedup();
        assert!(
            unique.len() < cells.len(),
            "повторов нет вовсе: клетки отсеиваются, чего оригинал не делает"
        );
        // Центр габарита — сосед всех шести клеток кольца, поэтому лежит в списке шесть раз...
        assert_eq!(cells.iter().filter(|&&c| c == here).count(), 6);
        // ...и исчезает целиком, стоит носителю занять свою клетку.
        let mut occupied = occupied;
        occupied[here] = true;
        assert!(!drop_cells(&grid, &occupied, here, 1).contains(&here));
    }

    /// ⭐ **Оболочка габарита у `sub_55C0D0` — `1 / 6 / 12`, а не `1 / 7 / 19`.**
    ///
    /// `[ДИЗ 0x55C139/0x55C187]` развилка по `прототип+0x30` собирает РАЗНЫЕ наборы: у среднего
    /// своя клетка не входит, у крупного не входят ни своя, ни первое кольцо. Занятость
    /// ([`crate::logic::hex::footprint`], `sub_55B580`) наоборот накапливает.
    ///
    /// ⛔ КРАСНЕЕТ на реализации, которая берёт здесь `hex::footprint`: у среднего вышло бы `7`
    /// клеток оболочки вместо `6`, у крупного `19` вместо `12`.
    #[test]
    fn the_drop_shell_is_one_six_twelve_and_not_the_occupancy_footprint() {
        use crate::logic::hex::{footprint, size_shell};
        for parity in [4usize, 5] {
            assert_eq!(size_shell(4, parity, 0), vec![(4, parity)]);
            assert_eq!(size_shell(4, parity, 1).len(), 6);
            assert_eq!(size_shell(4, parity, 2).len(), 12);
            // Своей клетки нет ни у одной оболочки крупнее человека.
            assert!(!size_shell(4, parity, 1).contains(&(4, parity)));
            assert!(!size_shell(4, parity, 2).contains(&(4, parity)));
            // А у занятости — ровно наоборот: 1 / 7 / 19, и своя клетка первая.
            assert_eq!(footprint(4, parity, 0).len(), 1);
            assert_eq!(footprint(4, parity, 1).len(), 7);
            assert_eq!(footprint(4, parity, 2).len(), 19);
            assert_eq!(footprint(4, parity, 2)[0], (4, parity));
            // Пересечения второй оболочки с первым кольцом нет.
            for cell in size_shell(4, parity, 2) {
                assert!(!size_shell(4, parity, 1).contains(&cell));
            }
        }
    }

    // -- мутация 1: вместимость проверяется ВНУТРИ посадки ------------------------------------

    /// ⭐ **Посадка НЕ смотрит на вместимость** — свойство 1 в доке модуля.
    ///
    /// ⛔ КРАСНЕЕТ на реализации, которая сверяет вместимость в [`CrewStrategy::board`]: у
    /// оригинала в теле слота 4 нет ни одного сравнения со счётчиком, а `sub_598770`/`sub_5824F0`
    /// зовут соседние слоты мимо слота 3.
    #[test]
    fn boarding_itself_has_no_capacity_test_at_all() {
        let mut crew = CrewStrategy::new();
        // Вместимость «ноль», и слот 3 такую посадку не пропустил бы...
        assert!(!can_board(false, TEAM_CREATED, TEAM_PLAYER_SQUAD, 0, 0));
        // ...а слот 4, позванный напрямую, сажает всё равно, сколько ни зови.
        for passenger in 1..=5 {
            crew.board(passenger, false, 0, None);
        }
        assert_eq!(
            crew.count(),
            5,
            "посадка отказала по вместимости: сравнение переехало не в ту дверь"
        );
    }

    /// ⭐ Предел — у слота 3, и он СТРОГО больше (`[ДИЗ 0x58052C: jle]`).
    #[test]
    fn the_capacity_gate_is_strictly_greater_and_lives_in_slot_three() {
        // Вместимость 2: пускает при экипаже 0 и 1, отказывает при 2.
        assert!(can_board(false, TEAM_CREATED, TEAM_PLAYER_SQUAD, 2, 0));
        assert!(can_board(false, TEAM_CREATED, TEAM_PLAYER_SQUAD, 2, 1));
        assert!(
            !can_board(false, TEAM_CREATED, TEAM_PLAYER_SQUAD, 2, 2),
            "полный носитель принял третьего: сравнение не строгое"
        );
        // Уже сидящий не садится вторично -- первое из трёх условий.
        assert!(!can_board(true, TEAM_CREATED, TEAM_PLAYER_SQUAD, 9, 0));
        // Сторона: ничейный пускает любого, занятый -- только свою.
        assert!(can_board(false, TEAM_CREATED, TEAM_ENEMY, 9, 0));
        assert!(can_board(false, TEAM_PLAYER_SQUAD, TEAM_PLAYER_SQUAD, 9, 0));
        assert!(
            !can_board(false, TEAM_PLAYER_SQUAD, TEAM_ENEMY, 9, 0),
            "чужой сел в занятый носитель"
        );
    }

    // -- мутация 2: ничейный носитель НЕ наследует сторону ------------------------------------

    /// ⭐ **Ничейный носитель принимает сторону первого севшего и отдаёт её последним вышедшим** —
    /// свойство 2.
    ///
    /// ⛔ КРАСНЕЕТ на реализации без наследования: `carrier_takes_side` остался бы `false`, и
    /// техника никогда не попадала бы в обход `(0x200, 4, 0x3B0000)` четвёртого прохода выхода с
    /// уровня.
    #[test]
    fn an_unowned_carrier_takes_the_side_of_the_first_aboard_and_gives_it_back_with_the_last() {
        let mut crew = CrewStrategy::new();
        let first = crew.board(7, true, 0, None);
        assert!(
            first.carrier_takes_side,
            "ничейный носитель не принял сторону севшего"
        );
        // Второй садится в УЖЕ занятый носитель -- сторона больше не меняется.
        let second = crew.board(8, false, 0, None);
        assert!(!second.carrier_takes_side);
        assert_eq!(crew.count(), 2);

        // Выходит первый -- сторона остаётся, экипаж не пуст.
        let out = crew.unboard(7);
        assert!(
            !out.carrier_loses_side,
            "носитель отдал сторону, пока в нём ещё кто-то сидит"
        );
        assert_eq!(out.crew_left, 1);
        // Выходит последний -- и вот теперь носитель снова ничей.
        let last = crew.unboard(8);
        assert!(last.carrier_loses_side, "опустевший носитель остался чужим");
        assert_eq!(last.crew_left, 0);
    }

    // -- мутация 3: порог водителя сравнивается зеркально -------------------------------------

    /// ⭐ **`порог <= навык` → за руль**, свойство 3.
    ///
    /// ⛔ КРАСНЕЕТ на зеркальном сравнении (`навык <= порог`): водителем становился бы тот, кто
    /// водить НЕ умеет, а умелый оставался бы пассажиром.
    #[test]
    fn the_driver_threshold_is_compared_the_way_the_jump_reads_it() {
        assert!(
            takes_the_wheel(20, Some(24)),
            "навык выше порога -- за руль"
        );
        assert!(takes_the_wheel(20, Some(20)), "равенство -- за руль (jg)");
        assert!(
            !takes_the_wheel(24, Some(20)),
            "порог выше навыка -- не за руль; сравнение зеркальное"
        );
        // KDR-30: `None` — «не человек» (машина, торговец): механики нет, за руль не садится.
        assert!(!takes_the_wheel(0, None));
    }

    /// ⭐ Место водителя занимается ТОЛЬКО пустым, а счётчик растёт всякому — свойство 4.
    #[test]
    fn the_wheel_is_taken_once_but_everybody_is_counted() {
        let mut crew = CrewStrategy::new();
        assert!(crew.board(3, false, 20, Some(24)).became_driver);
        assert_eq!(crew.driver(), Some(3));
        // Второй умеет водить ЛУЧШЕ, и всё равно остаётся пассажиром.
        assert!(!crew.board(4, false, 20, Some(99)).became_driver);
        assert_eq!(crew.driver(), Some(3));
        assert_eq!(crew.count(), 2, "второй севший не посчитан");
        // Не умеющий водить тоже считается.
        assert!(!crew.board(5, false, 20, Some(1)).became_driver);
        assert_eq!(crew.count(), 3);
    }

    /// ⭐ Освобождается место водителя только тому, кто в нём сидел; поиск нового заводится ровно
    /// тогда, когда экипаж не пуст, а руль свободен (`[ДИЗ 0x581531..0x58153F]`).
    #[test]
    fn only_the_driver_vacates_the_wheel_and_the_search_starts_on_both_conditions() {
        let mut crew = CrewStrategy::new();
        crew.board(3, false, 20, Some(24));
        crew.board(4, false, 20, Some(99));
        assert!(!crew.needs_a_new_driver(), "за рулём ещё сидят");

        // Выходит ПАССАЖИР -- руль не трогается.
        let out = crew.unboard(4);
        assert!(!out.driver_seat_vacated);
        assert_eq!(crew.driver(), Some(3));
        assert!(!crew.needs_a_new_driver());

        // Выходит ВОДИТЕЛЬ, но он же и последний -- искать некого.
        let out = crew.unboard(3);
        assert!(out.driver_seat_vacated);
        assert_eq!(crew.driver(), None);
        assert!(
            !crew.needs_a_new_driver(),
            "поиск водителя заведён в пустом носителе"
        );

        // А вот когда водитель вышел из НЕ пустого -- поиск нужен.
        let mut crew = CrewStrategy::new();
        crew.board(3, false, 20, Some(24));
        crew.board(4, false, 20, None);
        assert!(crew.unboard(3).driver_seat_vacated);
        assert!(crew.needs_a_new_driver());
        crew.seat_driver(4);
        assert_eq!(crew.driver(), Some(4));
        assert!(!crew.needs_a_new_driver());
    }
}
