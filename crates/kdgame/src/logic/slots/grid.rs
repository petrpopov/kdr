//! Сетка ячеек слота `Grid`: размещение, рост, ближайшее место, первый подходящий.

use super::*;

// Сетка ячеек

/// Куда растёт «бесконечная» сетка — колонка `expansion_mode`, поле `engine[10]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Expansion {
    /// `to_right` — `0`.
    #[default]
    ToRight,
    /// `to_down` — `1`.
    ToDown,
}

/// Режим вместимости слота — поле `engine[11]`. Колонка `unlimited` переопределяет `one_item`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Capacity {
    /// `0` — обычный слот: предметы кладутся в сетку.
    #[default]
    Normal,
    /// `1` — `one_item`: ровно один предмет, позиция всегда `(0, 0)`.
    OneItem,
    /// `2` — `unlimited`: сетка РАСТЁТ, когда предмет не влезает.
    Unlimited,
}

/// Прямоугольник ячеек `[x0, x1) × [y0, y1)`, как его пишут колонки `region0..region3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

/// Куда лёг предмет — ячейка левого верхнего угла.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub x: i32,
    pub y: i32,
}

/// Решётка занятости слота — `SlotsEngine`.
///
/// `sub_4860E0` (`0x4860E0`) держит `x` в `+4`, `y` в `+8`, ширину в ЯЧЕЙКАХ в `+0xC`, высоту в
/// `+0x10`, а саму решётку — вектором векторов (строки в `+20..24`, шаг 12 байт на строку),
/// ячейка `rows[y][x]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: i32,
    pub(super) height: i32,
    /// `rows[y][x]`.
    pub(super) cells: Vec<Vec<i32>>,
    pub(super) capacity: Capacity,
    pub(super) expansion: Expansion,
    /// `engine[12]` (`+0x30`), колонка `left_align` — направление first-fit, и БОЛЬШЕ ничего:
    /// отрисовку оно не трогает (`sub_484E00` — два читателя, оба про скан). Имя колонки —
    /// ловушка: истинный смысл поля «набивать от ПРАВОГО края», и таков ровно один шипнутый слот
    /// (`S_BACKPACK`). См. [`Grid::set_fill_from_right`].
    pub(super) fill_from_right: bool,
}

impl Grid {
    /// `sub_4860E0` (`0x4860E0`) — создать сетку `width × height` ячеек с пиксельным началом
    /// `(x, y)`; все ячейки нулевые.
    #[must_use]
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Grid {
        let rows = height.max(0) as usize;
        let columns = width.max(0) as usize;
        Grid {
            x,
            y,
            width: width.max(0),
            height: height.max(0),
            cells: vec![vec![CELL_FREE; columns]; rows],
            capacity: Capacity::Normal,
            expansion: Expansion::ToRight,
            fill_from_right: false,
        }
    }

    /// Пиксельный регион виджета: `(x, y, x + 10w, y + 10h)` — `0x486129`.
    #[must_use]
    pub fn region(&self) -> [i32; 4] {
        [
            self.x,
            self.y,
            self.x + CELL_PIXELS * self.width,
            self.y + CELL_PIXELS * self.height,
        ]
    }

    #[must_use]
    pub const fn width(&self) -> i32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> i32 {
        self.height
    }

    #[must_use]
    pub const fn capacity_mode(&self) -> Capacity {
        self.capacity
    }

    #[must_use]
    pub const fn expansion(&self) -> Expansion {
        self.expansion
    }

    pub fn set_capacity(&mut self, capacity: Capacity) {
        self.capacity = capacity;
    }

    pub fn set_expansion(&mut self, expansion: Expansion) {
        self.expansion = expansion;
    }

    #[must_use]
    pub const fn fills_from_right(&self) -> bool {
        self.fill_from_right
    }

    /// `engine[12]`, колонка `left_align` уже В ИНВЕРТИРОВАННОМ виде — ровно то, что кладёт
    /// [`SlotDef::left_align`] (`0x484F52`: `neg eax; sbb eax,eax; inc eax`).
    pub fn set_fill_from_right(&mut self, from_right: bool) {
        self.fill_from_right = from_right;
    }

    /// Значение ячейки, или `None` за пределами сетки.
    #[must_use]
    pub fn cell(&self, x: i32, y: i32) -> Option<i32> {
        if x < 0 || y < 0 {
            return None;
        }
        self.cells
            .get(y as usize)
            .and_then(|row| row.get(x as usize))
            .copied()
    }

    /// `sub_486080` (`0x486080`) — залить `[x0, x1) × [y0, y1)` значением.
    ///
    /// Порядок циклов оригинала — внешний по `x`, внутренний по `y`; на результат он не влияет,
    /// но записан здесь, чтобы не пришлось выяснять это второй раз.
    pub fn fill_rect(&mut self, rect: CellRect, value: i32) {
        let mut x = rect.x0;
        while x < rect.x1 {
            let mut y = rect.y0;
            while y < rect.y1 {
                if x >= 0 && y >= 0 {
                    if let Some(cell) = self
                        .cells
                        .get_mut(y as usize)
                        .and_then(|row| row.get_mut(x as usize))
                    {
                        *cell = value;
                    }
                }
                y += 1;
            }
            x += 1;
        }
    }

    /// `sub_485EE0` (`0x485EE0`) — экранный пиксель в координаты ячейки.
    ///
    /// `cellX = (mx - region.left - abs.x) / 10`, `cellY = (my - region.top - abs.y) / 10`, и
    /// деление ЗНАКОВОЕ, с трункацией к нулю (`imul 0x66666667; sar edx,2; shr; add` —
    /// `0x485F21`). Функция НЕ проверяет границы: это делает [`Grid::cell_is_open`].
    #[must_use]
    pub fn pixel_to_cell(
        mouse_x: i32,
        mouse_y: i32,
        left: i32,
        top: i32,
        abs: (i32, i32),
    ) -> (i32, i32) {
        (
            (mouse_x - left - abs.0) / CELL_PIXELS,
            (mouse_y - top - abs.1) / CELL_PIXELS,
        )
    }

    /// `sub_485470` (`0x485470`) — точка внутри сетки И ячейка не «занята навсегда».
    ///
    /// `0 <= cx < cols && 0 <= cy < rows && rows[cy][cx] != 2` — сравнение идёт ТОЛЬКО с
    /// двойкой, поэтому ячейка, занятая предметом, считается открытой.
    #[must_use]
    pub fn cell_is_open(&self, x: i32, y: i32) -> bool {
        self.cell(x, y)
            .is_some_and(|value| value != CELL_ALWAYS_BUSY)
    }

    /// Свободен ли прямоугольник `w × h` ячеек с углом в `(x, y)` — все ячейки внутри сетки и
    /// равны [`CELL_FREE`].
    #[must_use]
    pub fn fits(&self, x: i32, y: i32, width: i32, height: i32) -> bool {
        if width <= 0 || height <= 0 {
            return false;
        }
        (0..height).all(|dy| (0..width).all(|dx| self.cell(x + dx, y + dy) == Some(CELL_FREE)))
    }

    /// `sub_484100` (`0x484100`) — уложить предмет `width × height` ячеек.
    ///
    /// Возвращает ячейку, в которую он лёг, и помечает её [`CELL_TAKEN`].
    ///
    /// Три режима, все три из колонок таблицы слотов:
    ///
    /// * [`Capacity::OneItem`] — сетка не используется вовсе, предмет всегда встаёт в `(0, 0)` и
    ///   только если слот пуст.
    /// * [`Capacity::Unlimited`] — если предмет не влез, сетка РАСТЁТ: [`Expansion::ToDown`]
    ///   добавляет строку, иначе столбец, и попытка повторяется.
    /// * [`Capacity::Normal`] — первое свободное место или отказ.
    ///
    /// ⚠️ **Прежняя реконструкция порядка скана ОПРОВЕРГНУТА 2026-08-12 дизассемблером**
    /// Порт выбирал направление по
    /// [`Grid::expansion`]; на самом деле:
    ///
    /// * порядок скана задаёт ОТДЕЛЬНОЕ поле `engine[12]` — колонка `left_align`
    ///   ([`Grid::fills_from_right`]), а `expansion_mode` (`engine[10]`) управляет ТОЛЬКО
    ///   направлением роста (`sub_484E00`, `0x484E00–0x484E42`);
    /// * обе ветки скана идут **по СТОЛБЦАМ** — `X` снаружи, `Y` внутри: `sub_4854F0`
    ///   (`0x4854F0–0x4855D8`, внешний `inc edi` по X) слева направо, `sub_485E00`
    ///   (`0x485E00–0x485ED9`, внешний `dec edi; jns`) справа налево. Обхода по строкам,
    ///   который порт делал при `to_down`, в движке нет ни в одной ветке;
    /// * растущая сетка растёт **один раз и сразу на весь размер предмета** (`+height` строк при
    ///   `to_down`, `+width` столбцов при `to_right`), после чего делается РОВНО ОДНА повторная
    ///   попытка. Порт растил по одной ячейке в цикле.
    ///
    /// Три режима, все три из колонок таблицы слотов:
    ///
    /// * [`Capacity::OneItem`] — сетка не используется вовсе, предмет всегда встаёт в `(0, 0)` и
    ///   только если слот пуст.
    /// * [`Capacity::Unlimited`] — одна попытка, рост, вторая попытка.
    /// * [`Capacity::Normal`] — первое свободное место или отказ.
    ///
    /// Не воспроизведено: `engine[13]` (`+0x34`) — при единице предмет всегда встаёт в `(0,0)`
    /// с успехом, но это поле **не приходит из таблицы слотов**, и кто его ставит, не прочитано
    /// (UNRESOLVED разведки). У порта источника для него нет, поэтому ветки нет.
    pub fn place(&mut self, width: i32, height: i32) -> Option<Placed> {
        match self.capacity {
            Capacity::OneItem => {
                if self.cells.iter().flatten().any(|&cell| cell != CELL_FREE) {
                    return None;
                }
                Some(Placed { x: 0, y: 0 })
            }
            Capacity::Normal => self.take_first_fit(width, height),
            Capacity::Unlimited => {
                if let Some(placed) = self.take_first_fit(width, height) {
                    return Some(placed);
                }
                self.grow(width, height);
                self.take_first_fit(width, height)
            }
        }
    }

    /// Рост «бесконечного» слота: `to_down` дописывает `height` СТРОК длиной со строку 0,
    /// `to_right` — `width` нулей в КАЖДУЮ строку. Один раз, на весь размер предмета.
    pub(super) fn grow(&mut self, width: i32, height: i32) {
        match self.expansion {
            Expansion::ToDown => {
                let columns = self
                    .cells
                    .first()
                    .map_or(self.width.max(0) as usize, Vec::len);
                for _ in 0..height.max(0) {
                    self.cells.push(vec![CELL_FREE; columns]);
                    self.height += 1;
                }
            }
            Expansion::ToRight => {
                let added = width.max(0);
                if self.cells.is_empty() && added > 0 {
                    self.cells.push(Vec::new());
                    self.height = 1;
                }
                for row in &mut self.cells {
                    row.extend(std::iter::repeat_n(CELL_FREE, added as usize));
                }
                self.width += added;
            }
        }
    }

    /// ≙ `sub_486600` — уложить предмет ВОКРУГ желаемой ячейки: спиральный поиск
    /// первого свободного прямоугольника от `(x, y)` наружу.
    ///
    /// `[ДИЗ sub_486600]` (поправка к `recon-drop-tail` §5.2, тело прочитано 2026-09-07): два
    /// вложенных цикла с чередующимся знаком шага (`v18 += v21 * (2*(v21&1) - 1)`,
    /// `v20 += v23 * (…)`), старт от желаемой ячейки; кандидат проверяется границами, значением
    /// ячеек (`!= 2`, то есть `always_busy` исключены) и свободностью всего прямоугольника
    /// (`sub_484460`); ничего не нашлось — `0`. Рост сетки ([`Capacity::Unlimited`]) на ЭТОМ
    /// пути не происходит: рост живёт в скане [`Self::place`], а желаемая позиция прыгает мимо
    /// скана. [`Capacity::OneItem`] до спирали не доходит (своя ветка в `sub_484100`).
    ///
    /// Порядок обхода: кольца `ring = 0,1,2,…` от желаемой ячейки, внутри кольца — все `(dx,dy)`
    /// с `max(|dx|,|dy|) == ring`. Обход оригинала (`sub_486600`, ревью 2026-09-07) — не кольца
    /// Чебышёва, а чередующиеся раскрытия по осям с X-внешним порядком (старт зажат `min(x, W-x)`);
    /// множество кандидатов то же, порядок равных — другой, золотыми данными не закреплён —
    /// закреплён контракт «ближайшее свободное место вокруг желаемой». ⚠️ Ветка `Unlimited`
    /// (`engine[11]==2`) у оригинала игнорирует желаемую ячейку (первый подходящий по
    /// `left_align` + рост сетки); порт гонит её через эту спираль без роста — на шипнутых
    /// данных недостижимо (единственный unlimited — S_GROUND, выходит по `NoStorage`).
    pub fn place_near(&mut self, x: i32, y: i32, width: i32, height: i32) -> Option<Placed> {
        if width <= 0 || height <= 0 {
            return None;
        }
        for ring in 0..=(self.width + self.height).max(0) {
            for (dx, dy) in ring_offsets(ring) {
                let (cx, cy) = (x + dx, y + dy);
                if cx < 0 || cy < 0 {
                    continue;
                }
                let open = (0..height).all(|dy| {
                    (0..width).all(|dx| {
                        self.cell(cx + dx, cy + dy)
                            .is_some_and(|cell| cell != CELL_ALWAYS_BUSY)
                    })
                });
                if open && self.fits(cx, cy, width, height) {
                    self.fill_rect(
                        CellRect {
                            x0: cx,
                            y0: cy,
                            x1: cx + width,
                            y1: cy + height,
                        },
                        CELL_TAKEN,
                    );
                    return Some(Placed { x: cx, y: cy });
                }
            }
        }
        None
    }

    pub(super) fn take_first_fit(&mut self, width: i32, height: i32) -> Option<Placed> {
        // `XN = W - w + 1`, `YN = H - h + 1`, оба зажаты нулём (`cmovle`), и обе функции скана
        // ходят по одному диапазону `[0, W-w]` -- зеркально друг другу.
        let last_x = self.width - width;
        let rows = self.height - height;
        let found = if self.fill_from_right {
            // `sub_485E00`: внешний цикл ВНИЗ по X, раннего выхода «предмет шире сетки» нет --
            // `cmovle` зажимает X в 0, и отказ приходит от проверки прямоугольника.
            (0..=last_x.max(0)).rev().find_map(|x| {
                (0..=rows)
                    .find(|&y| self.fits(x, y, width, height))
                    .map(|y| Placed { x, y })
            })
        } else {
            // `sub_4854F0`: `if XN <= 0: return 0`, затем внешний цикл ВВЕРХ по X.
            if last_x < 0 {
                return None;
            }
            (0..=last_x).find_map(|x| {
                (0..=rows)
                    .find(|&y| self.fits(x, y, width, height))
                    .map(|y| Placed { x, y })
            })
        }?;
        self.fill_rect(
            CellRect {
                x0: found.x,
                y0: found.y,
                x1: found.x + width,
                y1: found.y + height,
            },
            CELL_TAKEN,
        );
        Some(found)
    }
}
