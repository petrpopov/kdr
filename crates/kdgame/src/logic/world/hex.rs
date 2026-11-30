//! Топология гекс-сетки: смещения соседей, проходимость рёбер, загрузочная «запечатка сплошных
//! гексов», мир↔гекс. [`crate::logic::grid`] только читает файл; здесь числам придаётся смысл (отдельно:
//! тесты парсера и оракула пишутся против «что говорит файл», смесь с «что выводит загрузчик»
//! сделала бы расхождение неоднозначным).
//!
//! # Два порога; цена ребра — флаг, а не шкала
//!
//! Цены `0..=100`; **`0` свободный проход, `100` стена** (обратное прежней записи в [`crate::logic::grid`]
//! и `docs/inventory-game-data.md`). Два порога в разное время, НЕ одно число:
//!
//! * **[`MOVE_BLOCK_THRESHOLD`] = 80**: «можно ли пересечь ребро сейчас» (`sub_55C3F0`,
//!   `sub_55AC80`; `0x50`, знаковое `cmp …, 50h; jge reject`);
//! * **[`SEAL_SOLID_THRESHOLD`] = 50**: один раз, загрузчиком, «сплошной» ли гекс (`sub_43A950`,
//!   [`seal_solid_hexes`]). **1052 гекса / 1820 рёбер** в `50..80` (корпусной гейт `logic_hex.rs`):
//!   правила расходятся, не опечатка.
//!
//! **Цена — булево, `edge_cost()` с сырым числом у модуля нет.** 12% рёбер в `1..99` выглядят как
//! штраф, но единственная операция над полем — сравнение с порогом; волна (`sub_55A080`) идёт
//! плоским `nd = dist + 1`. Градиент редактора движок выбрасывает; будущий поиск пути обязан
//! повторить это.
//!
//! **Проходимость смотрит только на УХОДЯЩИЙ гекс** ([`edge_passable`]: `hex.costs[dir]`, как
//! единственное чтение `sub_55C3F0`). После [`seal_solid_hexes`] ≈1600 из 837640 рёбер (0.19%)
//! расходятся с обратным ребром соседа: данные кодируют односторонние рёбра, симметричность их
//! убрала бы.
//!
//! # Шесть направлений (`dword_703FB0` @ `0x703FB0`)
//!
//! `0` — мировой `+X`, далее по 60°. `NEIGHBOUR_OFFSETS` `[y & 1][dir]`: **odd-r offset**
//! (нечётные ряды на `+0.5` по X, [`hex_to_world`]), `(dx, dy)` зависит от чётности ряда ТЕКУЩЕГО
//! гекса, `costs` адресуется сырым `dir`. Противоположное — `(d + 3) % 6` ([`opposite`]). **Таблица
//! снята из PE байт в байт**, второй ревьюер сверил с `NEIGHBOUR_OFFSETS` точно; данные: x-major
//! ([`crate::logic::grid::Grid::index`]) и обратное чтение центров
//! ([`hex_to_world`]/[`world_to_hex_coords`]) даёт 142325 из 142333 (row-major — 142154),
//! `logic_hex.rs`.
//!
//! Разведка сообщила самосогласованность корпуса 97.13% (22/31 карт на 100%) через
//! `blocked(costs[d] @ P) == blocked(costs[(d+3)%6] @ neighbour(P, d))`. **Порт воспроизвести не
//! смог**: сырые данные ~88.9%, после [`seal_solid_hexes`] 99.81% (11/31 на 100%); другие пороги
//! 88.9/88.9/85.2/92.4%, смена чётности 86.7%. Число — непроверяемое историческое утверждение;
//! корректность держится на PE и 142325 центрах.
//!
//! # Мир↔гекс (`sub_40E9F0`, `0x40E9F0`)
//!
//! [`world_to_hex_coords`] воспроизводит Hex-Rays `sub_40E9F0` буквально. **Открытый риск, не
//! проверен по дизассемблеру**: Hex-Rays называет сравниваемое значение ЦЕЛОЙ частью `modf`, по
//! использованию это ДРОБНАЯ ([`f32::fract`], знак следует входу). По всем 31 сеткам: 284650 /
//! 284666 точек на радиусе < 0.42 и 142325 / 142333 центров дают верный гекс; промахи —
//! `spaceport_temp.grid` с ДАННЫМИ вне сетки (центр `(8, 25)` в файле `(5.5, 13.650635)`,
//! `13.650635 / 0.8660254 ≈ 15.76`): порча данных, не формулы.
//!
//! **Область: `wx >= -0.5`.** `fx = 0.5 + wx`, `fx.fract()` в обеих диагональных ветках; при
//! отрицательном `fx` (`wx < -0.5`) ветки читают не ту сторону теста, ответ ненадёжен (шаг `0.02`
//! через `wx = -0.5` скачет на колонку). Безвредно: координаты сеток `>= 0`, [`Grid::world_to_hex`]
//! даёт `None` вне границ; но функция публичная, и выбор мышью подаст точки мимо карты.
use crate::logic::grid::{Grid, Hex, EDGES};

/// Шаг через ребро блокирован, когда цена достигает этого числа: `sub_55C3F0` и `sub_55AC80` делают *знаковое* `cmp dword ptr […], 50h; jge reject`, `0x50` — десятичное 80, не 50 (почему не то же, что [`SEAL_SOLID_THRESHOLD`], см. док модуля).
pub const MOVE_BLOCK_THRESHOLD: i32 = 80;

/// Порог `sub_43A950` «сплошной ли гекс вообще»: применяется один раз загрузчиком ([`seal_solid_hexes`]), намеренно ниже [`MOVE_BLOCK_THRESHOLD`].
pub const SEAL_SOLID_THRESHOLD: i32 = 50;

/// Значение, которое [`seal_solid_hexes`] пишет в запечатанное обратное ребро: собственный литерал `sub_532750`, та же «стена», что в самих данных.
const SEALED_COST: i32 = 100;

/// Шесть смещений соседей `(dx, dy)`, индекс `[y & 1][dir]`: `dword_703FB0` из образа PE. Ряд 0 — чётный `y`, ряд 1 — нечётный; `dir` — тот же индекс, что у массива `costs` (odd-r раскладка и корпусная сверка в доке модуля).
const NEIGHBOUR_OFFSETS: [[(i32, i32); EDGES]; 2] = [
    // y чётный
    [(1, 0), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1)],
    // y нечётный
    [(1, 0), (1, 1), (0, 1), (-1, 0), (0, -1), (1, -1)],
];

/// Мировой шаг гекса вдоль ряда: `sqrt(3)/2`, измерен по корпусу (каждый ряд ровно так далеко от следующего). `HexSize` в формулах не участвует (`1.0` на всех 31 сетках, `sub_40E9F0` и код размещения загрузчика на него не ссылаются), поэтому это и голый шаг `1.0` по колонке в [`hex_to_world`] литералы.
pub const HEX_STEP_Y: f32 = 0.866_025_4;

/// Константы `sub_40E9F0` (литералы бинарника, `HexSize` не участвует): `R = 1/sqrt(3)`, `HR = R/2`, `RP = HR + R` (это ровно [`HEX_STEP_Y`], привязано к нему определением), `DP = 2*RP`, `IDP = 1/DP`.
const R: f32 = CORNER_RADIUS;

/// Радиус угла гекса `1/sqrt(3)` — литерал `sub_40E9F0` и `sub_585DE0` (`{ДИЗ .data 0x7079C8}`, байты
/// `3a cd 13 3f`); одно определение для логики, прохода сетки и отладочного инспектора.
pub const CORNER_RADIUS: f32 = 0.577_350_26;
const HR: f32 = 0.5 * R;
const RP: f32 = HEX_STEP_Y;
const DP: f32 = 2.0 * RP;
const IDP: f32 = 1.0 / DP;

/// Направление напротив `dir`: всегда `(dir + 3) % 6` в этой раскладке (проверено по корпусу).
#[must_use]
pub const fn opposite(dir: usize) -> usize {
    (dir + 3) % EDGES
}

/// Координаты соседа `(x, y)` по `dir` (`dir % 6`, выход за диапазон заворачивается, не паникует). `None` только когда смещение уходит в минус; верхней границы нет, потому что ширина/высота сетки функции неизвестны ([`Grid::neighbour`] — ограниченная индексированная форма).
#[must_use]
pub fn neighbour(x: usize, y: usize, dir: usize) -> Option<(usize, usize)> {
    let (dx, dy) = NEIGHBOUR_OFFSETS[y & 1][dir % EDGES];
    let nx = x as i64 + i64::from(dx);
    let ny = y as i64 + i64::from(dy);
    (nx >= 0 && ny >= 0).then_some((nx as usize, ny as usize))
}

/// ДВЕНАДЦАТЬ смещений `(dx, dy)` второго кольца вокруг гекса, индекс `[y & 1][slot]`: `dword_704010` из образа PE так же, как [`NEIGHBOUR_OFFSETS`] (`dword_703FB0`) и сразу за ним в памяти (`0x703FB0 + 2*6*8 = 0x704010`).
///
/// Единственный читатель — `sub_55C730`, вторая половина следа занимающего тела (`sub_55B580`, разведка `0x55D210`); порту нужна таблица дословно, а не выведенное «всё на дистанции 2»: движок пишет ЭТИ двенадцать клеток в этом порядке, метрики расстояния в цикле нет.
const SECOND_RING_OFFSETS: [[(i32, i32); 12]; 2] = [
    // y чётный
    [
        (2, 0),
        (1, 1),
        (1, 2),
        (0, 2),
        (-1, 2),
        (-2, 1),
        (-2, 0),
        (-2, -1),
        (-1, -2),
        (0, -2),
        (1, -2),
        (1, -1),
    ],
    // y нечётный
    [
        (2, 0),
        (2, 1),
        (1, 2),
        (0, 2),
        (-1, 2),
        (-1, 1),
        (-2, 0),
        (-1, -1),
        (-1, -2),
        (0, -2),
        (1, -2),
        (2, -1),
    ],
];

/// Сколько колец клеток занимает тело вокруг своего центра: форма, которую `sub_55B580`/`sub_55BAA0` (занять/освободить) пишут в поле занимающего таблицы клеток и которую разворачивает [`footprint`]. Движок пишет два вложенных теста
/// по коду размера, который сущность отдала посетителю (`if (size != 0) { первое кольцо; if (size != 2) { второе кольцо } }`), поэтому отображение слова `size` из `tech.txt` в число колец НЕ порядковое: [`crate::logic::people::TechSize::occupied_rings`] несёт неупорядоченную нумерацию enum.
pub const MAX_FOOTPRINT_RINGS: usize = 2;

/// Все клетки, которые занимает тело с центром `(x, y)` при заданном числе колец ([`MAX_FOOTPRINT_RINGS`] максимум, больше зажимается). Сначала центр, затем шесть клеток первого кольца в порядке `NEIGHBOUR_OFFSETS`, затем двенадцать второго в порядке
/// `SECOND_RING_OFFSETS`: порядок записи `sub_55B580`. **1 / 7 / 19 клеток** для `rings` `0` / `1` / `2`. Клетки с отрицательным смещением отбрасываются, как у [`neighbour`]; функция сетки не знает и верхней границы не применяет
/// (оригинал не применяет НИКАКОЙ границы и пишет прямо в таблицу клеток, из-за чего крупное тело у края карты там опасно, а здесь просто короче).
#[must_use]
pub fn footprint(x: usize, y: usize, rings: usize) -> Vec<(usize, usize)> {
    let mut cells = Vec::with_capacity(1 + 6 * rings.min(MAX_FOOTPRINT_RINGS));
    cells.push((x, y));
    let mut push = |dx: i32, dy: i32| {
        let nx = x as i64 + i64::from(dx);
        let ny = y as i64 + i64::from(dy);
        if nx >= 0 && ny >= 0 {
            cells.push((nx as usize, ny as usize));
        }
    };
    if rings >= 1 {
        for &(dx, dy) in &NEIGHBOUR_OFFSETS[y & 1] {
            push(dx, dy);
        }
    }
    if rings >= 2 {
        for &(dx, dy) in &SECOND_RING_OFFSETS[y & 1] {
            push(dx, dy);
        }
    }
    cells
}

/// ОБОЛОЧКА, которую перебирает `sub_55C0D0`, собирая свободные клетки вокруг тела (не
/// [`footprint`]).
///
/// `{ДИЗ 0x55C130..0x55C1AB}` развилка по полю прототипа `+0x30`, ветки собирают РАЗНЫЕ наборы:
///
/// ```text
/// 0x55c139  call 0x517350        ; [прототип+0x30] == 0 -- человек
/// 0x55c168    call 0x55c560(&cell,  &cell+1 )   ; ...ОДНА пара: сама клетка
/// 0x55c187  call 0x517310        ; [прототип+0x30] == 2 -- средний
/// 0x55c1ab    call 0x55c680(x, y, &out)         ; ...ШЕСТЬ пар первого кольца
///             (иначе)  call 0x55c730            ; ...ДВЕНАДЦАТЬ пар второго кольца
/// ```
///
/// У среднего своя клетка в набор НЕ входит, у крупного — ни своя, ни первое кольцо. [`footprint`]
/// (занятость, `sub_55B580`) накапливает `1` / `7` / `19`; здесь `1` / `6` / `12`.
#[must_use]
pub fn size_shell(x: usize, y: usize, rings: usize) -> Vec<(usize, usize)> {
    let offsets: &[(i32, i32)] = match rings {
        0 => return vec![(x, y)],
        1 => &NEIGHBOUR_OFFSETS[y & 1],
        _ => &SECOND_RING_OFFSETS[y & 1],
    };
    offsets
        .iter()
        .filter_map(|&(dx, dy)| {
            let nx = x as i64 + i64::from(dx);
            let ny = y as i64 + i64::from(dy);
            (nx >= 0 && ny >= 0).then_some((nx as usize, ny as usize))
        })
        .collect()
}

/// ПОЛОСА корпуса для шага `(x, y) →dir`: клетки переднего края следа, чьё ребро `dir` и сосед за ним решают, можно ли машине сделать этот шаг (`sub_55AD30`). `None` — клетка ушла в минус (оригинал отвергает шаг: `sub_55C3F0` начинается с `cmp <0 → false`); верхнюю границу проверяет вызывающий по сетке.
/// - `rings == 0` (человек, `tiny`; `sub_517350`, код размера 0): одна клетка — сама исходная {ДИЗ 0x55AD30: `sub_55C3F0(&a2, …)`};
/// - `rings == 1` (`small`, код 2, `sub_517310`): `sub_55C860` — соседи исходной в `dir-1`, `dir`, `dir+1` {ДИЗ 0x55C86D..0x55C8E7, таблица `dword_703FB0`};
/// - `rings >= 2` (`large`/`huge`): `sub_55C8F0` — пять клеток второго кольца `2dir-2`, `2dir-1`, `2dir`, `2dir+1` (через `dword_704018` = следующая запись той же таблицы), `2dir+2` с заворотом по 12 {ДИЗ 0x55C900..0x55C9CE, таблица `dword_704010`}.
///
/// Порядок — порядок проверки в `sub_55AD30` (цепочка `&&`, первая отказавшая клетка обрывает проверку).
#[must_use]
pub fn hull_strip(x: usize, y: usize, dir: usize, rings: usize) -> Vec<Option<(usize, usize)>> {
    let (cells, len) = hull_strip_cells(x, y, dir, rings);
    cells[..len].to_vec()
}

/// [`hull_strip`] без выделения памяти: клетки в массиве и их число (1, 3 или 5). Волна проходимости зовёт это на каждый шаг каждого гекса — `Vec` на шаг был заметной долей хода ИИ машин.
#[must_use]
pub fn hull_strip_cells(
    x: usize,
    y: usize,
    dir: usize,
    rings: usize,
) -> ([Option<(usize, usize)>; 5], usize) {
    let offset = |dx: i32, dy: i32| {
        let nx = x as i64 + i64::from(dx);
        let ny = y as i64 + i64::from(dy);
        (nx >= 0 && ny >= 0).then_some((nx as usize, ny as usize))
    };
    let dir = dir % EDGES;
    let mut cells = [None; 5];
    match rings {
        0 => {
            cells[0] = Some((x, y));
            (cells, 1)
        }
        1 => {
            for (cell, d) in
                cells
                    .iter_mut()
                    .zip([(dir + EDGES - 1) % EDGES, dir, (dir + 1) % EDGES])
            {
                let (dx, dy) = NEIGHBOUR_OFFSETS[y & 1][d];
                *cell = offset(dx, dy);
            }
            (cells, 3)
        }
        _ => {
            let slot = |index: i32| ((index + 12) % 12) as usize;
            let dir2 = 2 * dir as i32;
            for (cell, index) in
                cells
                    .iter_mut()
                    .zip([dir2 - 2, dir2 - 1, dir2, dir2 + 1, dir2 + 2])
            {
                let (dx, dy) = SECOND_RING_OFFSETS[y & 1][slot(index)];
                *cell = offset(dx, dy);
            }
            (cells, 5)
        }
    }
}

/// Можно ли ПОКИНУТЬ `hex` через ребро `dir` сейчас: [`MOVE_BLOCK_THRESHOLD`], рантайм-правило. `dir % 6`, выход за диапазон заворачивается, как у [`neighbour`]. Читает только свою сторону ребра (односторонние рёбра в доке модуля).
#[must_use]
pub fn edge_passable(hex: &Hex, dir: usize) -> bool {
    hex.costs[dir % EDGES] < MOVE_BLOCK_THRESHOLD
}

/// Все ли шесть рёбер `hex` не ниже [`SEAL_SOLID_THRESHOLD`]: предикат «сплошной» `sub_43A950`, загрузочное правило [`seal_solid_hexes`].
#[must_use]
pub fn hex_is_solid(hex: &Hex) -> bool {
    hex.costs.iter().all(|&cost| cost >= SEAL_SOLID_THRESHOLD)
}

/// Мировой центр гекса `(x, y)` на высоте `z`: `X = x + 0.5*(y&1)`, `Y = y * sqrt(3)/2`, `Z` без преобразования. Совпадает с каждым центром поставляемых `.grid` (корпусной гейт `logic_hex.rs`); для позиции только по координатам сетки (например выход поиска пути), а не чтения [`Hex::center`] из уже разобранной [`Grid`].
#[must_use]
pub fn hex_to_world(x: usize, y: usize, z: f32) -> [f32; 3] {
    let odd_row_shift = if y & 1 == 1 { 0.5 } else { 0.0 };
    [x as f32 + odd_row_shift, y as f32 * HEX_STEP_Y, z]
}

/// `sub_40E9F0`: СЫРЫЕ координаты сетки, в которые попадает мировая точка `(wx, wy)`; границы сетки не проверяются, результат может быть отрицательным или за краем карты (открытый риск `fract` против `modf` и область `wx >= -0.5` в доке модуля).
/// [`Grid::world_to_hex`] — проверяющая границы индексированная форма поверх.
#[must_use]
pub fn world_to_hex_coords(wx: f32, wy: f32) -> (i32, i32) {
    let t = R + wy;
    let dr = (IDP * t).floor();
    let mut y = 2 * (dr as i32);
    let local = t - dr * DP; // in [0, DP)
    let mut fx = 0.5 + wx;

    if local >= R - HR {
        if local >= HR + R {
            if local >= 2.0 * R {
                y += 1;
            } else {
                // Диагональная зона на ВЕРХНЕМ краю полосы двойного ряда.
                let f = fx.fract();
                let edge = if f >= 0.5 { (f - 1.0) * -R } else { f * R };
                if local - (HR + R) > edge {
                    y += 1;
                }
            }
        }
    } else {
        // Диагональная зона на НИЖНЕМ краю полосы двойного ряда.
        let f = fx.fract();
        let edge = if f >= 0.5 {
            (f - 0.5) * R
        } else {
            (f - 0.5) * -R
        };
        if local <= edge {
            y -= 1;
        }
    }

    if y & 1 != 0 {
        fx -= 0.5; // undo the odd row's world-space shift before flooring to a column index
    }
    (fx.floor() as i32, y)
}

/// Послезагрузочный проход `sub_532750` (Hex-Rays, строки ~601–640; **не проверен по
/// дизассемблеру**): для каждого гекса с [`hex_is_solid`] пишет `SEALED_COST` в обратное ребро
/// (`(d + 3) % 6`, [`opposite`]) каждого из шести соседей: вход В сплошной гекс снаружи запечатан,
/// даже при меньшей цене соседа.
///
/// **Порядок — часть поведения: один ПОСЛЕДОВАТЕЛЬНЫЙ проход по живому массиву, не «снимок, затем
/// применение».** Внешний цикл по `x`, внутренний по `y`, `sub_43A950` читает цены из того же
/// массива ([`crate::logic::grid::Grid::index`] x-major, обход `0..len` совпадает). Нельзя собирать
/// «сплошные» заранее: теряется каскад (гекс, ставший «сплошным» ТОЛЬКО из-за запечатки одного
/// ребра, запечатывает СВОИХ соседей); каскад меняет 9 гексов двух карт (на `police_dept` два
/// гекса, на `radar` семь) в сторону БОЛЬШЕГО запечатывания
/// (`sealing_cascades_the_same_way_a_hex_becoming_solid_mid_pass_does` в `logic_hex.rs`). Сосед вне
/// сетки ничего не запечатывает. Предпочтителен [`SealedGrid::seal`]: ТИП говорит, что запечатка
/// прошла.
pub fn seal_solid_hexes(grid: &mut Grid) {
    for index in 0..grid.hexes.len() {
        if !hex_is_solid(&grid.hexes[index]) {
            continue;
        }
        // `grid.coords`/`grid.neighbour` берут только `&self`, заимствование кончается до записи ниже.
        let Some((x, y)) = grid.coords(index) else {
            continue;
        };
        for dir in 0..EDGES {
            if let Some(neighbour_index) = grid.neighbour(x, y, dir) {
                grid.hexes[neighbour_index].costs[opposite(dir)] = SEALED_COST;
            }
        }
    }
}

/// [`Grid`] с применённым [`seal_solid_hexes`]: эквивалентная загрузчику форма, которую держит поиск пути и любой потребитель проходимости, а не голая [`Grid`] из [`Grid::parse`]. Различие нужно, чтобы «забыл запечатать» было ошибкой типов, а не молчаливым
/// путём сквозь стену (оба ревьюера отметили неоднозначность сырой/запечатанной как главный остаточный риск).
///
/// Только `Deref` (без `DerefMut`): сквозь него запечатанные цены не изменить, так что запечатка не может быть молча сломана; исходную [`Grid`] правят ДО запечатки. [`Grid::parse`] по-прежнему возвращает голую сетку (парсер привязан к файлу для своих тестов и оракула).
///
/// Вторым полем — счётчик правок цен ([`SealedGrid::revision`]): кеш волн ИИ узнаёт по нему, что рёбра менялись. В сравнение не входит (равны сетки с равными клетками).
#[derive(Debug, Clone)]
pub struct SealedGrid(Grid, u64);

impl PartialEq for SealedGrid {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl SealedGrid {
    /// Применяет [`seal_solid_hexes`] к `grid` и возвращает ручку, чей ТИП записывает, что проход шёл.
    #[must_use]
    pub fn seal(mut grid: Grid) -> Self {
        seal_solid_hexes(&mut grid);
        SealedGrid(grid, 0)
    }

    /// Снимает различие запечатанной/сырой и отдаёт обычную [`Grid`]: для вызывающего, которому надо хранить обе формы или отдать запечатанные данные коду старше этого типа.
    #[must_use]
    #[cfg(test)]
    pub fn into_inner(self) -> Grid {
        self.0
    }

    /// Доступ на запись для ЕДИНСТВЕННОЙ мутации, которую оригинал делает над уже запечатанными данными клеток: `sub_437170` (`0x437170`) переписывает шесть цен рёбер гекса при каждой смене состояния двери или лифта, давно после запечатки загрузчика
    /// (запечатка — загрузочный проход, не инвариант движка). Именованный метод, а не `DerefMut`: это путь двери ([`crate::logic::doors::write_edges`]), а не общий доступ, который молча сломал бы запечатку.
    pub fn door_edges_mut(&mut self) -> &mut Grid {
        self.1 += 1;
        &mut self.0
    }

    /// Дорисовка меток не трогает рёбра и не сбрасывает кеш поиска пути.
    pub(crate) fn crossing_joints_mut(&mut self) -> &mut Grid {
        &mut self.0
    }

    /// Сколько раз брали [`Self::door_edges_mut`]: единственный путь, которым цены рёбер меняются после запечатки. Равенство счётчиков двух чтений одной сетки значит «рёбра те же».
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.1
    }
}

impl std::ops::Deref for SealedGrid {
    type Target = Grid;

    fn deref(&self) -> &Grid {
        &self.0
    }
}

impl Grid {
    /// Проверенный по границам индекс гекса с мировой точкой `(wx, wy)`, или `None`, когда [`world_to_hex_coords`] падает вне `0..width` × `0..height`.
    #[must_use]
    pub fn world_to_hex(&self, wx: f32, wy: f32) -> Option<usize> {
        let (x, y) = world_to_hex_coords(wx, wy);
        let x = usize::try_from(x).ok()?;
        let y = usize::try_from(y).ok()?;
        self.index(x, y)
    }

    /// Индекс соседа `(x, y)` по `dir`, или `None`, когда сосед вне сетки (за `0` или за `width`/`height`).
    #[must_use]
    pub fn neighbour(&self, x: usize, y: usize, dir: usize) -> Option<usize> {
        let (nx, ny) = neighbour(x, y, dir)?;
        self.index(nx, ny)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(costs: [i32; EDGES]) -> Hex {
        Hex {
            center: [0.0; 3],
            costs,
            property: None,
        }
    }

    #[test]
    fn even_row_neighbour_offsets_match_the_spec_table() {
        assert_eq!(neighbour(5, 4, 0), Some((6, 4)));
        assert_eq!(neighbour(5, 4, 1), Some((5, 5)));
        assert_eq!(neighbour(5, 4, 2), Some((4, 5)));
        assert_eq!(neighbour(5, 4, 3), Some((4, 4)));
        assert_eq!(neighbour(5, 4, 4), Some((4, 3)));
        assert_eq!(neighbour(5, 4, 5), Some((5, 3)));
    }

    #[test]
    fn odd_row_neighbour_offsets_match_the_spec_table() {
        assert_eq!(neighbour(5, 5, 0), Some((6, 5)));
        assert_eq!(neighbour(5, 5, 1), Some((6, 6)));
        assert_eq!(neighbour(5, 5, 2), Some((5, 6)));
        assert_eq!(neighbour(5, 5, 3), Some((4, 5)));
        assert_eq!(neighbour(5, 5, 4), Some((5, 4)));
        assert_eq!(neighbour(5, 5, 5), Some((6, 4)));
    }

    // След занятости: `sub_55B580` / `sub_55C680` / `sub_55C730`.
    #[test]
    fn a_footprint_is_one_seven_or_nineteen_cells() {
        assert_eq!(footprint(5, 4, 0).len(), 1);
        assert_eq!(footprint(5, 4, 1).len(), 7);
        assert_eq!(footprint(5, 4, 2).len(), 19);
        assert_eq!(footprint(5, 5, 2).len(), 19, "odd rows count the same");
    }

    #[test]
    fn a_footprint_starts_at_its_own_centre_and_never_repeats_a_cell() {
        for (x, y) in [(5, 4), (5, 5), (9, 12), (2, 7)] {
            let cells = footprint(x, y, 2);
            assert_eq!(cells[0], (x, y), "the centre is written first");
            let unique: std::collections::BTreeSet<_> = cells.iter().copied().collect();
            assert_eq!(unique.len(), cells.len(), "no cell is claimed twice");
        }
    }

    /// Первое кольцо — ровно шесть [`neighbour`] в порядке [`neighbour`]: движок читает `sub_55C680` из ТОЙ ЖЕ таблицы `dword_703FB0`, что модуль использует для шагов, и расползтись они не должны.
    #[test]
    fn the_first_ring_is_the_six_neighbours_in_direction_order() {
        for (x, y) in [(5, 4), (5, 5)] {
            let expected: Vec<(usize, usize)> = (0..EDGES)
                .map(|dir| neighbour(x, y, dir).expect("in range"))
                .collect();
            assert_eq!(footprint(x, y, 1)[1..], expected[..]);
        }
    }

    /// Каждая клетка второго кольца в двух шагах и ни одна не в первом кольце: ловит ошибку переписи [`SECOND_RING_OFFSETS`] (`dword_704010` из образа PE) при ОБЕИХ чётностях рядов, таблицы действительно разные.
    #[test]
    fn the_second_ring_is_two_steps_out_on_both_parities() {
        for (x, y) in [(9, 12), (9, 13)] {
            let inner: std::collections::BTreeSet<(usize, usize)> =
                footprint(x, y, 1).into_iter().collect();
            let outer: Vec<(usize, usize)> = footprint(x, y, 2)[7..].to_vec();
            assert_eq!(outer.len(), 12);
            for cell in &outer {
                assert!(
                    !inner.contains(cell),
                    "{cell:?} is already a first-ring cell"
                );
                // Два шага: достижима из НЕКОТОРОЙ клетки первого кольца за ещё один шаг.
                let reachable = inner
                    .iter()
                    .any(|&(ix, iy)| (0..EDGES).any(|dir| neighbour(ix, iy, dir) == Some(*cell)));
                assert!(reachable, "{cell:?} is not one step past the first ring");
            }
        }
    }

    #[test]
    fn a_footprint_at_the_grid_origin_drops_the_cells_that_would_go_negative() {
        let cells = footprint(0, 0, 2);
        assert_eq!(cells[0], (0, 0));
        assert!(
            cells.len() < 19,
            "cells with a negative offset must be dropped, not wrapped"
        );
    }

    #[test]
    fn asking_for_more_rings_than_exist_is_clamped_rather_than_a_panic() {
        assert_eq!(footprint(5, 4, 99), footprint(5, 4, MAX_FOOTPRINT_RINGS));
    }

    #[test]
    fn walking_a_direction_then_its_opposite_returns_to_the_start_even_row() {
        for dir in 0..EDGES {
            let (nx, ny) = neighbour(5, 4, dir).expect("in range");
            assert_eq!(
                neighbour(nx, ny, opposite(dir)),
                Some((5, 4)),
                "dir {dir} did not round-trip from an even row"
            );
        }
    }

    #[test]
    fn walking_a_direction_then_its_opposite_returns_to_the_start_odd_row() {
        for dir in 0..EDGES {
            let (nx, ny) = neighbour(5, 5, dir).expect("in range");
            assert_eq!(
                neighbour(nx, ny, opposite(dir)),
                Some((5, 5)),
                "dir {dir} did not round-trip from an odd row"
            );
        }
    }

    #[test]
    fn a_neighbour_that_would_go_negative_is_none() {
        // Направление 3 (запад) из колонки 0 некуда.
        assert_eq!(neighbour(0, 4, 3), None);
        assert_eq!(
            neighbour(4, 0, 4),
            None,
            "dir 4 goes north-west on an even row"
        );
    }

    #[test]
    fn an_out_of_range_direction_wraps_rather_than_panics() {
        assert_eq!(neighbour(5, 4, 6), neighbour(5, 4, 0));
        assert_eq!(neighbour(5, 4, 7), neighbour(5, 4, 1));
    }

    #[test]
    fn zero_cost_is_passable_and_a_hundred_is_a_wall() {
        let h = hex([0, 0, 0, 0, 0, 0]);
        assert!(edge_passable(&h, 0));
        let wall = hex([100, 100, 100, 100, 100, 100]);
        assert!(!edge_passable(&wall, 0));
    }

    #[test]
    fn the_move_threshold_is_exactly_eighty() {
        let just_under = hex([79, 79, 79, 79, 79, 79]);
        let at_threshold = hex([80, 80, 80, 80, 80, 80]);
        assert!(edge_passable(&just_under, 3));
        assert!(!edge_passable(&at_threshold, 3));
    }

    #[test]
    fn move_threshold_lookup_wraps_the_direction_index() {
        // Только ребро 0 — стена: направление 6 обязано прочитать его, а не соседнее.
        let h = hex([100, 0, 0, 0, 0, 0]);
        assert!(!edge_passable(&h, 6));
        assert!(edge_passable(&h, 7));
    }

    #[test]
    fn hex_is_solid_needs_every_edge_over_the_seal_threshold() {
        assert!(hex_is_solid(&hex([50, 50, 50, 50, 50, 50])));
        assert!(hex_is_solid(&hex([100, 100, 100, 100, 100, 100])));
        assert!(!hex_is_solid(&hex([49, 100, 100, 100, 100, 100])));
    }

    #[test]
    fn a_hex_solid_by_the_seal_threshold_can_still_have_a_passable_edge() {
        // 60 это >= SEAL_SOLID_THRESHOLD (50), но < MOVE_BLOCK_THRESHOLD (80): гекс «сплошной» для запечатки, хотя каждое его ребро по отдельности ещё проходимо; пороги независимы, не вложены.
        let sixty = hex([60, 60, 60, 60, 60, 60]);
        assert!(hex_is_solid(&sixty));
        assert!(edge_passable(&sixty, 0));
        // 49 ниже ОБОИХ порогов: не сплошной, не заблокирован.
        assert!(!hex_is_solid(&hex([49, 49, 49, 49, 49, 49])));
        assert!(edge_passable(&hex([49; EDGES]), 0));
    }

    #[test]
    fn hex_to_world_matches_the_even_and_odd_row_shift() {
        assert_eq!(hex_to_world(0, 0, 1.5), [0.0, 0.0, 1.5]);
        assert_eq!(hex_to_world(1, 0, 0.0), [1.0, 0.0, 0.0]);
        // Пример из дока: 77-я запись h_house.grid (индекс 77, x=1 y=0) стоит в (1.0, 0.0, ...) сразу после 76-й (индекс 76, x=0 y=76): новая колонка, не продолжение ряда.
        assert_eq!(hex_to_world(0, 76, 0.0)[1], 76.0 * HEX_STEP_Y);
        let odd = hex_to_world(3, 1, 0.0);
        assert_eq!(odd, [3.5, HEX_STEP_Y, 0.0]);
    }

    #[test]
    fn world_to_hex_coords_round_trips_every_synthetic_centre() {
        for y in 0..40usize {
            for x in 0..40usize {
                let [wx, wy, _] = hex_to_world(x, y, 0.0);
                assert_eq!(
                    world_to_hex_coords(wx, wy),
                    (x as i32, y as i32),
                    "({x}, {y}) -> world ({wx}, {wy}) did not round-trip"
                );
            }
        }
    }

    #[test]
    fn world_to_hex_coords_is_well_behaved_at_the_very_edge_of_its_domain() {
        // wx = -0.5 — документированная граница (fx = 0.5 + wx = 0.0, ещё неотрицательно); малый шаг внутри области (wy = 0.0 держит оба случая в плоской средней полосе, диагональные ветки не идут) ведёт себя как любой одногексовый шаг.
        assert_eq!(world_to_hex_coords(-0.6, 0.0), (-1, 0));
        assert_eq!(world_to_hex_coords(-0.4, 0.0), (0, 0));
    }

    fn synthetic_grid(width: usize, height: usize) -> Grid {
        let mut hexes = Vec::with_capacity(width * height);
        for x in 0..width {
            for y in 0..height {
                hexes.push(Hex {
                    center: hex_to_world(x, y, 0.0),
                    costs: [0; EDGES],
                    property: None,
                });
            }
        }
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: Vec::new(),
        }
    }

    #[test]
    fn grid_hex_uses_x_major_indexing() {
        // width=57, height=77: индекс файла 77 — (x=1, y=0), как в примере h_house.
        let grid = synthetic_grid(57, 77);
        assert_eq!(grid.index(1, 0), Some(77));
        assert_eq!(grid.hex(1, 0).unwrap().center, hex_to_world(1, 0, 0.0));
        assert_eq!(grid.coords(77), Some((1, 0)));
        assert_eq!(grid.coords(76), Some((0, 76)));
    }

    #[test]
    fn grid_world_to_hex_finds_every_synthetic_centre() {
        let grid = synthetic_grid(12, 9);
        for (index, h) in grid.hexes.iter().enumerate() {
            assert_eq!(
                grid.world_to_hex(h.center[0], h.center[1]),
                Some(index),
                "hex {index} did not round-trip through Grid::world_to_hex"
            );
        }
    }

    #[test]
    fn grid_world_to_hex_is_none_past_the_edge() {
        let grid = synthetic_grid(4, 4);
        assert_eq!(grid.world_to_hex(-10.0, -10.0), None);
        assert_eq!(grid.world_to_hex(1000.0, 1000.0), None);
    }

    #[test]
    fn sealing_blocks_the_neighbours_entrance_but_not_their_other_edges() {
        // Линия 3x1: гекс 1 сплошной (все рёбра 100); гексы 0 и 2 сначала открыты.
        let mut grid = synthetic_grid(3, 1);
        grid.hexes[1].costs = [100; EDGES];
        grid.hexes[0].costs = [0; EDGES];
        grid.hexes[2].costs = [0; EDGES];
        seal_solid_hexes(&mut grid);
        // Ребро направления 0 гекса 0 (на восток, к гексу 1) теперь запечатано...
        assert_eq!(grid.hexes[0].costs[0], 100);
        // ...а остальные его рёбра нетронуты.
        assert!(grid.hexes[0].costs[1..].iter().all(|&c| c == 0));
        // Ребро направления 3 гекса 2 (на запад, к гексу 1) тоже запечатано.
        assert_eq!(grid.hexes[2].costs[3], 100);
        assert!(grid.hexes[2].costs[..3].iter().all(|&c| c == 0));
    }

    #[test]
    fn sealing_leaves_a_non_solid_hexs_neighbours_untouched() {
        let mut grid = synthetic_grid(3, 1);
        grid.hexes[1].costs = [49, 100, 100, 100, 100, 100]; // one edge under the seal threshold
        grid.hexes[0].costs = [0; EDGES];
        grid.hexes[2].costs = [0; EDGES];
        seal_solid_hexes(&mut grid);
        assert!(grid.hexes[0].costs.iter().all(|&c| c == 0));
        assert!(grid.hexes[2].costs.iter().all(|&c| c == 0));
    }

    #[test]
    fn sealing_a_hex_at_the_edge_of_the_grid_does_not_panic() {
        // Единственный сплошной гекс без соседей: no-op, не крах.
        let mut grid = synthetic_grid(1, 1);
        grid.hexes[0].costs = [100; EDGES];
        seal_solid_hexes(&mut grid); // must not panic
        assert_eq!(grid.hexes[0].costs, [100; EDGES]);
    }

    #[test]
    fn seal_threshold_is_fifty_not_eighty() {
        // Ребро ровно 50 делает гекс сплошным, ровно 49 нет (SEAL_SOLID_THRESHOLD).
        let mut grid = synthetic_grid(3, 1);
        grid.hexes[1].costs = [50; EDGES];
        grid.hexes[0].costs = [0; EDGES];
        seal_solid_hexes(&mut grid);
        assert_eq!(
            grid.hexes[0].costs[0], 100,
            "50 is already solid by the seal rule"
        );
    }

    #[test]
    fn sealing_cascades_when_a_hex_only_becomes_solid_mid_pass() {
        // Три гекса подряд: гекс 0 сплошной. Гекс 1 на сырых данных НЕ сплошной (западное ребро dir 3 равно 1), но остальные пять рёбер ровно на пороге (50). Гекс 0 первым (порядок 0, 1, 2, x-major файла) запечатывает ребро dir 3 гекса 1 в 100, и гекс 1 становится СПЛОШНЫМ
        // в этом же проходе, а значит запечатывает обратное ребро гекса 2. Вариант «собрать сплошные заранее, затем применить» это пропустит: в снимке гекс 1 не сплошной, и гекс 2 останется открытым.
        let mut grid = synthetic_grid(3, 1);
        grid.hexes[0].costs = [100; EDGES];
        grid.hexes[1].costs = [50, 50, 50, 1, 50, 50];
        grid.hexes[2].costs = [0; EDGES];

        seal_solid_hexes(&mut grid);

        assert_eq!(
            grid.hexes[1].costs[3], 100,
            "hex 0 must seal hex 1's west edge first"
        );
        assert_eq!(
            grid.hexes[2].costs[3], 100,
            "hex 1, now solid mid-pass, must cascade and seal hex 2's west edge too -- a \
             snapshot-based seal would leave this at 0"
        );
    }

    #[test]
    fn sealed_grid_applies_the_same_seal_as_the_free_function() {
        let mut expected = synthetic_grid(3, 1);
        expected.hexes[1].costs = [100; EDGES];
        expected.hexes[0].costs = [0; EDGES];
        expected.hexes[2].costs = [0; EDGES];
        seal_solid_hexes(&mut expected);

        let mut raw = synthetic_grid(3, 1);
        raw.hexes[1].costs = [100; EDGES];
        raw.hexes[0].costs = [0; EDGES];
        raw.hexes[2].costs = [0; EDGES];
        let sealed = SealedGrid::seal(raw);

        assert_eq!(sealed.hexes, expected.hexes);
    }
}
