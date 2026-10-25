//! Поиск пути по [`SealedGrid`]: `PassFieldCalcer` / `PathCalcer` / `AccessibilityCalcer` оригинала
//! как ОДНА структура ([`PassField`]) с тремя запросами только на чтение — оригинал и есть одно
//! волновое поле, заполняемое раз и читаемое тремя способами. Ни A*, ни очереди с приоритетом, ни
//! раннего выхода — см. «почему не что-то умнее» перед любым изменением. Основания для адресов —
//! `recon/annotations/kdgame.jsonl`.
//!
//! # Конвейер и надёжность оснований стадий
//!
//! ```text
//! PassFieldCalcer (sub_55A080) -> floods a distance field over the WHOLE map, BFS by levels
//! PathCalcer      (sub_55A720) -> descends the ALREADY-FILLED field from a target back to a start
//! AccessibilityCalcer (sub_530530) -> reads the "what did the wave hit" table the flood built
//! ```
//! **`sub_55A080` (заливка) — только псевдокод Hex-Rays** (рекон `partial`): [`PassField::compute`]
//! воспроизводит его буквально, инструкции никто не проходил. **`sub_55A720` (спуск)
//! дизассемблирован целиком** (адреса — в доке [`PassField::path_to`]). `sub_530530` — только
//! Hex-Rays. Одно [`PassField`], потому что у оригинала один массив `dist` и одна таблица
//! блокировщиков на троих.
//!
//! # Почему не A*, не очередь с приоритетом, не взвешенные рёбра
//!
//! * **Заливка — плоский невзвешенный BFS.** Внутренний цикл `sub_55A080` безусловно считает `nd =
//!   cell(p).dist + 1`, никогда `dist + edge_cost`. Числа `0..100` из [`crate::logic::grid::Hex::costs`]
//!   читаются ОДИН раз на ребро как булево ([`hex::edge_passable`]: `< 80` шагнуть можно); весом их
//!   не считает ничто. Dijkstra/A* с ценой ребра как весом нашёл бы другие пути на любой карте с
//!   ребром `1..79`; мутация `nd = dist[p] + 1 + costs[dir]` ломает и инвариант завершения
//!   [`PassField::path_to`] (`dist` предшественника ровно на `1` меньше).
//! * **Заливка не ограничена лимитом MP.** `limit` (аргумент `sub_55A080`, уже в ГЕКСАХ:
//!   `sub_581A90` делит MP на цену гекса до вызова) решает лишь, какие гексы попадут в «границу»
//!   ([`PassField::border`]); `cell(*).dist` пишется для каждого достижимого гекса.
//!   [`PassField::reachable`] воспроизводит наблюдаемое («в зоне» ⇔ `dist <= limit`) предикатом над
//!   готовым полем, поэтому у [`PassField::compute`] нет `limit`. Остановка заливки по радиусу —
//!   «очевидная» оптимизация, делающая ложным `the_wave_is_not_truncated_by_any_limit` (tests).
//! * **Очереди с приоритетом нет.** Каждый шаг стоит 1, BFS по уровням (два фронта) идёт в порядке
//!   кратчайших прыжков; `swap(cur, next)` оригинала — весь алгоритм.
//!
//! # Что модуль НЕ воспроизводит
//!
//! 1. **Исключение по занятости.** `sub_55AC80` пускает шаг в занятый гекс, если «сторона» ходящего
//!    равна 4 (игрок) и верны `sub_576A80(occupant) && !sub_5172E0(occupant, 512)` — семантику
//!    предикатов рекон не восстановил (догадка: «союзник/техника» и «выведен из строя»). Замыкание
//!    `occupant` блокирует «занятый» гекс безусловно; исключение ляжет на замыкание вызывающего.
//! 2. **`globalFlag` `AccessibilityCalcer`** (`sub_5C3800`) — `bool`-аргумент
//!    [`PassField::accessible`]. Рекон (`0x5C3800`, `partial`, **Hex-Rays only**): боевой режим
//!    наоборот — `sub_530530` гейтит `sub_5C3800() || cost <= budget + 1`, ВНЕ БОЯ достижим любой
//!    гекс. `GameScene` выводит флаг из зрения (`combat_mode`); оверлей досягаемости применяет то
//!    же правило через `GameScene::overlay_anchor_budget_hexes`.
//! 3. ~~Второй вход заливки для техники~~ — воспроизведён: [`PassField::compute_hull`] (`sub_55D4C0`
//!    → `sub_55A3D0` → `sub_55AD30`, модуль `hull`). Альтернативные маршруты ([`PathAlgo`], YOLO)
//!    ходят по графу пешего потока и полосу корпуса не перепроверяют.
//!
//! # Двери и динамическая проходимость (не здесь)
//!
//! Переключатель двери оригинала (`sub_437170`) переписывает хранимую цену ребра: `open` пишет `0`,
//! закрыто — `100`, на ОБОИХ рёбрах (своё и обратное соседа `(d+3)%6`); **открытие двери уничтожает
//! ненулевую цену рельефа ребра** (закрытие не восстанавливает). Модуль берёт [`SealedGrid`] как
//! есть: вызывающий передаёт сетку с отражённым состоянием двери.
//!
//! # Что раньше при заливке: ребро или занятость? (не определено)
//!
//! [`PassField::compute`] проверяет [`hex::edge_passable`] до `occupant`: гекс за закрытой дверью о
//! занятости не спрашивают, сущность там НИКОГДА не попадает в таблицу блокировщиков
//! ([`PassField::accessible`] даёт `false` и при `global = true`). Псевдокод `sub_55AC80` порядок
//! не фиксирует — произвольный выбор порта; важен для боя («можно ли атаковать охранника за
//! дверью»).
//!
//! # Точная семантика спуска `PathCalcer` (подтверждено дизассемблером)
//!
//! [`PassField::path_to`] воспроизводит `sub_55A720` инструкция в инструкцию. За ОДНУ итерацию
//! внешнего цикла, скан шести соседей ТЕКУЩЕГО центра `(x, y)`:
//!
//! * **`best` стартует КАК сам центр** (`0x55A77F`/`0x55A782`): шаг в сторону на том же уровне
//!   принимается, только если побеждает квадрат расстояния ЦЕНТРА до `ref` (на первой итерации `ref
//!   == (x, y)`, работает лишь строгий спуск).
//! * **По направлениям `0..6`**: границы (`sub_533F30`, чистая), поиск соседа
//!   ([`Grid::index`](crate::logic::grid::Grid::index)), чтение `dist` (`nd`); пропуск при `nd == -1`.
//! * **`nd + 1 == d`** (`0x55a831`/`0x55a833`): принять БЕЗУСЛОВНО, без сравнения с `best`
//!   (`0x55a869`: `d <- nd` сразу).
//! * **Центр на весь скан только ЧИТАЕТСЯ**: `var_10`/`var_14` пишутся раз в конце ВНЕШНЕГО цикла
//!   (`0x55A8A4`/`0x55A8AA`), смещения считаются от `var_14`, перезагружаемого каждую итерацию
//!   (`0x55a88c`). Каждый кандидат — настоящий сосед ОДНОГО центра.
//! * **`d` может упасть НЕСКОЛЬКО раз за скан**: следующее направление сверяется с НОВЫМ `d`; гекс
//!   на несколько уровней ближе (достижим, только потому что прямое ребро к нему запечатано) тоже
//!   принимается, при `d == 0` цикл ломается (`0x55a7c4`). На реальных данных бывает
//!   (`tests::a_descent_can_settle_on_a_coincidentally_far_neighbour_within_one_scan`) — буква
//!   алгоритма, не дефект.
//! * **`nd == d`**: ничья — сравнить `sqDist(candidate, ref)` с `sqDist(best, ref)` строго `<`
//!   (`0x55a861 jge` отвергает `>=`: точная ничья оставляет РАННИЙ выбор — меньший индекс
//!   направления). `d` не меняется; save/restore `var_18` (`0x55a86f`/`0x55a87d`) — регистры под
//!   scratch сравнения.
//! * **После скана**: если никто не побил центр (`found == 0`, `0x55a89e`), оригинал
//!   останавливается с частичным выводом, порт считает поле испорченным. Иначе центр переходит в
//!   `best`, при `d == 0` цикл останавливается БЕЗ повторной записи (`0x55a8b2`): `start` в выход
//!   не попадает (`push_back` в НАЧАЛЕ внешнего цикла, `0x55A785`, уже записал каждый гекс, где
//!   ходок стоял).
//!
//! ## Почему «фиксированный `d`» был неверен
//!
//! Первый дизайн порта (фиксированный `d` на весь скан, сравнение после скана) считал, что иначе
//! спуск «перепрыгнет» гекс; с неподвижным центром это не реализуется. Сравнение по всему корпусу
//! (234 782 пары (start, target), 31 карта): 1 353 пары (0.58%) расходятся, всегда на гекс ДЛИННЕЕ
//! у фиксированного `d`. Корпусный гейт `logic_path.rs` фиксирует итоги верного дизайна.
//!
//! # Следствие на данных: шаг спуска может пересечь стену
//!
//! [`PassField::path_to`] не проверяет [`hex::edge_passable`] (читает только `dist`, как оригинал):
//! сосед того же уровня через несвязанный маршрут может выиграть ничью у настоящего
//! предшественника. **Бывает в данных**: `bar.grid`, спуск к гексу 2559 `(44, 7)`; кандидаты — 2618
//! (направление 1) и 2560 (направление 2).
//!
//! * Ребро 2559–2618 запечатано В ОБЕ стороны (`100`/`100`): 2618 на том же уровне по совпадению.
//! * Ребро 2559–2560 — настоящее **ОДНОСТОРОННЕЕ**: 2560 -> 2559 (направление 5) стоит `1`, по нему
//!   заливка и дала 2559 его `dist`, а 2559 -> 2560 (направление 2) стоит `80`
//!   ([`hex::MOVE_BLOCK_THRESHOLD`]). Односторонние рёбра — редкое (~0.19%) свойство данных.
//! * **Порядок направлений не решает**: 2618 выигрывает по существу (квадрат смещения `52` против
//!   `61`), при любом порядке скана.
//!
//! Корпусный гейт `logic_path.rs` ИЗМЕРЯЕТ (не валит), как часто шаг пересекает непроходимое ребро
//! на 31 картах: утверждать ноль значило бы утверждать ложное о верно воспроизведённом алгоритме.
//!
//! [`hex`]: crate::logic::hex
//! [`Grid::index`]: crate::logic::grid::Grid::index

use crate::logic::grid::EDGES;
use crate::logic::hex::{self, SealedGrid};
use std::collections::HashMap;

mod alt;
mod hull;
pub use alt::PathAlgo;

/// Запись `dword_70FFD0` — таблицы «во что упёрлась волна»: для сущности, занимающей гекс, куда
/// заливка шагнуть не смогла, — дешёвая цена входа и гекс, на котором стояла заливка. Оригинал —
/// массив на 256 слотов по id (сброс `cost = -1` перед каждой заливкой, `sub_55A080`);
/// `AccessibilityCalcer` (`sub_530530`) ищет по одному id, поэтому [`HashMap`] с «нет записи»
/// вместо `cost == -1` поведенчески тождествен и не режет уровень 256 блокирующими сущностями.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blocker {
    /// Цена ВХОДА в занятый гекс — `dist` гекса фронта плюс шаг (`nd`), а не `dist - 1` занятого
    /// гекса: занятый гекс `dist` не получает вовсе (см. заметку о занятости в
    /// [`PassField::compute`]).
    pub cost: u32,
    /// Гекс фронта, от которого волна отступила (`p`). **Подтверждено**: {ДИЗ 0x55AD0B/0x55AD12}
    /// `sub_55AC80` пишет `[ebp+8]`/`[ebp+0xc]` в `{+4, +8}` записи, единственный вызывающий
    /// `sub_55A080` передаёт туда РАСШИРЯЮЩИЙСЯ гекс (`sub_55AC80(from.x, from.y, into.x, into.y,
    /// dir, nd)`), не занятый; [`PassField::compute`] пишет то же `p`.
    pub from: usize,
}

/// Один кандидат скана спуска [`PassField::path_to`] — именованная структура вместо позиционного
/// кортежа из четырёх безымянных чисел.
#[derive(Debug, Clone, Copy)]
struct Candidate {
    index: usize,
    x: usize,
    y: usize,
}

/// До какой глубины [`PassField::compute_hull_bounded`] ведёт волну.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    /// Вся карта — обычная заливка.
    Whole,
    /// Только гексы в пределах `limit` прыжков: обещан набор [`PassField::reachable`] с тем же лимитом (и меньшим), больше ничего.
    Depth(u32),
    /// Пока `target` не получит расстояние: обещан [`PassField::path_to`] к нему (спуск оригинала), больше ничего.
    Target(usize),
}

/// Волновое поле расстояний от одного гекса `start` плюс таблица блокировщиков заливки — полный
/// выход `PassFieldCalcer` (`sub_55A080`) и вход запросов [`PassField::path_to`] /
/// [`PassField::border`] / [`PassField::accessible`]. НЕ заимствует [`SealedGrid`]: сетка живёт у
/// того же владельца (`GameScene`), а заимствующее поле в безопасном Rust самоссылочно. `path_to` и
/// `border` берут сетку параметром и сверяют с `PassField::hex_count`: ДРУГАЯ сетка даёт громкую
/// панику.
#[derive(Clone, PartialEq, Eq)]
pub struct PassField {
    /// `-1` — не достигнут (сентинел оригинала); `>= 0` — число прыжков от `start`.
    dist: Vec<i32>,
    /// Число гексов сетки, по которой посчитано поле, — не сама сетка, а чтобы поймать заведомо не ту.
    hex_count: usize,
    blockers: HashMap<u32, Blocker>,
    start: usize,
    /// Каким способом [`PassField::path_to`] выбирает маршрут ({ОТСТ решение владельца}: YOLO-опция, у оригинала всегда спуск).
    algo: PathAlgo,
    /// Корпус ходока в кольцах ([`PassField::compute_hull`]): `0` — шаг по ребру центра, иначе по полосе.
    rings: usize,
}

/// Нарочно кратко: стандартный derive печатал бы весь `dist` (тысячи записей) и таблицу
/// блокировщиков на каждый `{:?}`.
impl std::fmt::Debug for PassField {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PassField")
            .field("start", &self.start)
            .field("hex_count", &self.hex_count)
            .field("blockers", &self.blockers.len())
            .finish_non_exhaustive()
    }
}

impl PassField {
    /// Заливка (`sub_55A080`) от `start` по каждому гексу `grid`: BFS по уровням (два фронта),
    /// каждый проходимый шаг стоит `1`; `occupant(hex_index)` отдаёт id сущности в гексе (`None` —
    /// свободно); проходимость — [`hex::edge_passable`] по ребру УХОДЯЩЕГО гекса, как одностороннее
    /// чтение `sub_55AC80`.
    ///
    /// `start` никогда не считается занятым («и это не сам ходящий» оригинала): обеспечено ЗДЕСЬ,
    /// иначе каждый вызов обязан бы отфильтровывать ходящего (первый ход записал бы тело
    /// блокировщиком с ценой `1`). Занятый гекс `dist` не получает вовсе — недостижим для
    /// [`PassField::reachable`], отсутствует в [`PassField::path_to`]. Порядок
    /// `edge_passable`/`occupant` — в доке модуля. `occupant` зовётся до шести раз на достигнутый
    /// гекс (десятки тысяч на карту), держать O(1). **Не** переставлять проверку `dist[q] != -1`
    /// перед `occupant` как «пропуск вызовов»: это меняет НАБЛЮДАЕМУЮ последовательность вызовов у
    /// непрозрачного `occupant`. Паника, если `start` — не индекс гекса `grid`.
    #[must_use]
    pub fn compute(
        grid: &SealedGrid,
        start: usize,
        occupant: impl Fn(usize) -> Option<u32>,
    ) -> Self {
        let mut field = Self::compute_original(grid, start, occupant);
        field.algo = PathAlgo::configured();
        field
    }

    /// Выбрать способ маршрута вручную (тесты и вызовы, которым настройки не нужны).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn with_algo(mut self, algo: PathAlgo) -> Self {
        self.algo = algo;
        self
    }

    /// [`PassField::compute`] без чтения настроек: маршрут — спуск оригинала.
    #[must_use]
    pub fn compute_original(
        grid: &SealedGrid,
        start: usize,
        occupant: impl Fn(usize) -> Option<u32>,
    ) -> Self {
        Self::compute_original_hull(grid, start, 0, occupant)
    }

    /// Заливка для ходока с корпусом в `rings` колец ([`hex::footprint`]): у `rings == 0` — ровно
    /// [`PassField::compute`]; у машины шаг `p →dir` проверяет не ребро центра, а ПОЛОСУ корпуса
    /// ([`hex::hull_strip`], предикат `sub_55AD30` волны `sub_55A3D0`): каждая клетка полосы в
    /// сетке, её ребро `dir` проходимо, а сосед за ним не занят ([`hull`]).
    #[must_use]
    pub fn compute_hull(
        grid: &SealedGrid,
        start: usize,
        rings: usize,
        occupant: impl Fn(usize) -> Option<u32>,
    ) -> Self {
        let mut field = Self::compute_original_hull(grid, start, rings, occupant);
        field.algo = PathAlgo::configured();
        field
    }

    /// [`PassField::compute_hull`] без чтения настроек.
    #[must_use]
    pub fn compute_original_hull(
        grid: &SealedGrid,
        start: usize,
        rings: usize,
        occupant: impl Fn(usize) -> Option<u32>,
    ) -> Self {
        Self::compute_hull_impl(grid, start, rings, Bound::Whole, occupant)
    }

    /// [`PassField::compute_hull`], оборванный по `bound` ([`Bound`]): ровно те же расстояния там, где поле обещано, остальное недостигнуто. Для ИИ, которому нужен либо набор в пределах лимита хода, либо путь к одной клетке, а не вся карта (десятки тысяч гексов на каждое тело).
    /// Обрыв допустим только для спуска оригинала: другие способы маршрута ([`PathAlgo`]) читают весь граф волны, и на них обрыв молча сменил бы выбор пути, поэтому при них считается целое поле.
    #[must_use]
    pub fn compute_hull_bounded(
        grid: &SealedGrid,
        start: usize,
        rings: usize,
        bound: Bound,
        occupant: impl Fn(usize) -> Option<u32>,
    ) -> Self {
        let algo = PathAlgo::configured();
        let bound = if algo == PathAlgo::Original {
            bound
        } else {
            Bound::Whole
        };
        let mut field = Self::compute_hull_impl(grid, start, rings, bound, occupant);
        field.algo = algo;
        field
    }

    fn compute_hull_impl(
        grid: &SealedGrid,
        start: usize,
        rings: usize,
        bound: Bound,
        occupant: impl Fn(usize) -> Option<u32>,
    ) -> Self {
        assert!(
            start < grid.hexes.len(),
            "start hex {start} is out of bounds for a {}-hex grid",
            grid.hexes.len()
        );
        let mut dist = vec![-1i32; grid.hexes.len()];
        dist[start] = 0;
        let mut blockers: HashMap<u32, Blocker> = HashMap::new();
        let mut current = vec![start];
        let mut next = Vec::new();
        let mut level = 0u32;
        while !current.is_empty() {
            match bound {
                Bound::Whole => {}
                // Фронт на лимите: дальше только `dist > limit`, а их спрашивают одним `reachable(limit)`.
                Bound::Depth(limit) if level >= limit => break,
                Bound::Depth(_) => {}
                // Цель уже получила расстояние на прошлом уровне; спуск читает только `dist <= dist[target]`.
                Bound::Target(target) if dist.get(target).is_some_and(|&d| d != -1) => break,
                Bound::Target(_) => {}
            }
            level += 1;
            for &p in &current {
                let (x, y) = grid
                    .coords(p)
                    .expect("wave-front index is always in bounds");
                let nd = dist[p] + 1;
                for dir in 0..EDGES {
                    if rings > 0 {
                        // Машина: шаг решает полоса корпуса, ребро центра не читается {ДИЗ 0x55AD30}.
                        let nd_u32 =
                            u32::try_from(nd).expect("nd is dist[p] + 1 with dist[p] >= 0");
                        match hull::strip_step(grid, x, y, dir, rings, start, &occupant) {
                            hull::StripStep::Open => {}
                            hull::StripStep::Blocked => continue,
                            hull::StripStep::Occupied { id, at } => {
                                // Запись блокировщика — клетка ПОЛОСЫ, не центр {ДИЗ 0x55C4D9..0x55C4E2: `*a2`}.
                                let write = blockers
                                    .get(&id)
                                    .is_none_or(|existing| nd_u32 < existing.cost);
                                if write {
                                    blockers.insert(
                                        id,
                                        Blocker {
                                            cost: nd_u32,
                                            from: at,
                                        },
                                    );
                                }
                                continue;
                            }
                        }
                        let Some(q) = grid.neighbour(x, y, dir) else {
                            continue;
                        };
                        if dist[q] == -1 || dist[q] > nd {
                            dist[q] = nd;
                            next.push(q);
                        }
                        continue;
                    }
                    // Дешёвое ребро центра — первым: стена отсекает шаг до арифметики координат (порядок отказов на результат не влияет, все они `continue`).
                    if !hex::edge_passable(&grid.hexes[p], dir) {
                        continue;
                    }
                    let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                        continue;
                    };
                    let Some(q) = grid.index(nx, ny) else {
                        continue;
                    };
                    if q != start {
                        if let Some(id) = occupant(q) {
                            // `nd` = `dist[p] + 1` при `dist[p] >= 0` (сюда доходят только гексы
                            // фронта), никогда не отрицателен.
                            let nd_u32 =
                                u32::try_from(nd).expect("nd is dist[p] + 1 with dist[p] >= 0");
                            let write = match blockers.get(&id) {
                                Some(existing) => nd_u32 < existing.cost,
                                None => true,
                            };
                            if write {
                                blockers.insert(
                                    id,
                                    Blocker {
                                        cost: nd_u32,
                                        from: p,
                                    },
                                );
                            }
                            continue;
                        }
                    }
                    if dist[q] == -1 || dist[q] > nd {
                        dist[q] = nd;
                        next.push(q);
                    }
                }
            }
            std::mem::swap(&mut current, &mut next);
            next.clear();
        }
        PassField {
            hex_count: grid.hexes.len(),
            dist,
            blockers,
            start,
            algo: PathAlgo::Original,
            rings,
        }
    }

    #[must_use]
    #[cfg(test)]
    pub fn start(&self) -> usize {
        self.start
    }

    /// Число прыжков от `PassField::start` до `index`, `None` — не достигнут (вне сетки или
    /// недостижим, в том числе занятые гексы, [`PassField::compute`]).
    #[must_use]
    pub fn distance(&self, index: usize) -> Option<u32> {
        self.dist
            .get(index)
            .copied()
            .and_then(|d| u32::try_from(d).ok())
    }

    /// Все гексы в пределах `limit_hexes` прыжков — наблюдаемая форма «волны, обрезанной лимитом
    /// хода», применённая к готовому полю (заливка сама не обрезается — док модуля); так
    /// воспроизводится `dist <= limit` у `AccessibilityCalcer` и подсветки зоны.
    pub fn reachable(&self, limit_hexes: u32) -> impl Iterator<Item = usize> + '_ {
        self.dist.iter().enumerate().filter_map(move |(index, &d)| {
            let d = u32::try_from(d).ok()?;
            (d <= limit_hexes).then_some(index)
        })
    }

    /// ДРУГОЙ выход той же заливки (вектор `border` в `sub_55A080`, строится с `limit`): каждый
    /// гекс в пределах `limit_hexes` прыжков от `PassField::start`, который НЕ полностью
    /// внутренний — он ровно на лимите (`dist == limit_hexes`) или хоть одно из шести направлений
    /// вне сетки либо закрыто правилом `canStep` заливки (ребро И занятость, `sub_55AC80`; счётчик
    /// `passable < 6` оригинала).
    ///
    /// **Источник данных `front_grid`, подтверждено дизассемблированной цепочкой**: `sub_5C1E80`
    /// пушит `a4=3`, `a3=0` и выходной вектор, зовёт `sub_55C270` и отдаёт результат менеджеру
    /// оверлеев (`crate::level::grid_pass`; ctor `sub_585BB0`, рисование `sub_585D60`) слоем `1`:
    ///
    /// ```text
    /// 005c1efe  lea eax, [ebp-0x18]   ; the output vector sub_55C270 just filled
    /// 005c1f01  push eax              ;   -> sub_5478C0's 2nd stack argument
    /// 005c1f02  push 1                ;   -> sub_5478C0's 1st: the LAYER SLOT
    /// 005c1f04  call 0x546870         ; takes NO arguments (see below)
    /// 005c1f09  mov ecx, eax          ; ...its return value is the `this` of
    /// 005c1f0b  call 0x5478c0         ;    the __thiscall that follows
    /// ```
    ///
    /// ⚠️ **`sub_546870(1, …)` в `sub_527060` у Hex-Rays — артефакт.** Функция аргументов не берёт:
    /// ленивый синглтон-геттер менеджера оверлеев (`if ((dword_70FD5C & 1) == 0) { … dword_70FD58 =
    /// sub_585BB0(); … } return &dword_70FD54;`), а аргументы — пуши следующего `__thiscall`
    /// (`sub_5478C0(v5, v7)`). По байтам на `0x5270ea` та же форма, так что **`sub_527060`
    /// публикует слой `1`**; прочитаны все шесть вызовов `sub_5478C0` (таблица слотов —
    /// `GameScene::grid_overlay_layers`). В `sub_55D3B0` пуши `0x55d3fe`/`0x55d401` кладут
    /// `calcer+12` в `a9` и `calcer+8` в `a8`; в слой идёт `a8` (граница), `a9` («каждый гекс,
    /// которого коснулась волна») на этом пути `NULL`. `a4` — БИТОВАЯ МАСКА (Hex-Rays показал лишь
    /// `v4 & 1`): бит 0 — «писать блокирующие сущности в `dword_70FFD0`», бит 1 — «занятый гекс
    /// блокирует, только если `*(byte*)(sub_5164E0(occupant)+8) != 0`». Из 48 вызовов `sub_55C270`
    /// передаётся только `0` (ИИ) или `3` (игрок/UI, в том числе `sub_5C1E80`).
    ///
    /// Считается постпроходом по готовому полю, а не по ходу [`PassField::compute`]: всё, от чего
    /// зависит, статично, МНОЖЕСТВО одинаково, а порядок обнаружения (здесь по индексу) — нет,
    /// зависящему от порядка метод не годится. Опционален: платит позвавший. `occupant` — ТОТ ЖЕ
    /// предикат, что в `compute`; `grid` — та же сетка (проверка по `PassField::hex_count`).
    #[must_use]
    pub fn border(
        &self,
        grid: &SealedGrid,
        limit_hexes: u32,
        occupant: impl Fn(usize) -> Option<u32>,
    ) -> Vec<usize> {
        assert_eq!(
            grid.hexes.len(),
            self.hex_count,
            "PassField::border called with a {}-hex grid, but this field was computed against a \
             {}-hex one -- these must be the same grid",
            grid.hexes.len(),
            self.hex_count
        );
        let mut border = Vec::new();
        for index in 0..self.dist.len() {
            let Some(d) = self.distance(index) else {
                continue;
            };
            if d > limit_hexes {
                continue;
            }
            if d == limit_hexes {
                border.push(index);
                continue;
            }
            let (x, y) = grid.coords(index).expect("index in bounds");
            let mut passable_count = 0u32;
            if self.rings > 0 {
                // Счётчик `v42` волны `sub_55A3D0` растёт на каждом шаге, который пропустил `sub_55AD30`.
                for dir in 0..EDGES {
                    if grid.neighbour(x, y, dir).is_some()
                        && hull::strip_step(grid, x, y, dir, self.rings, self.start, &occupant)
                            == hull::StripStep::Open
                    {
                        passable_count += 1;
                    }
                }
                if passable_count < 6 {
                    border.push(index);
                }
                continue;
            }
            for dir in 0..EDGES {
                let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                    continue;
                };
                let Some(qi) = grid.index(nx, ny) else {
                    continue;
                };
                if hex::edge_passable(&grid.hexes[index], dir) && occupant(qi).is_none() {
                    passable_count += 1;
                }
            }
            if passable_count < 6 {
                border.push(index);
            }
        }
        border
    }

    /// Запись таблицы блокировщиков для `entity`, если заливка её встретила
    /// ([`PassField::accessible`] — запрос, ради которого таблица есть).
    #[must_use]
    pub fn blocker(&self, entity: u32) -> Option<&Blocker> {
        self.blockers.get(&entity)
    }

    /// `AccessibilityCalcer` (`sub_530530`): считается ли `entity` (жилец, записанный заливкой в
    /// таблицу блокировщиков) «достижимой настолько», чтобы взаимодействовать при бюджете
    /// `budget_hexes`. Пример: `field.accessible(entity_id, /* budget_hexes */ 5, /* global */
    /// true)`. `false`, если заливка сущность не записала. Иначе `global` — `sub_5C3800`, т.е. **НЕ
    /// в бою** (`combat_mode` — его отрицание) — полностью обходит бюджет: вне боя достижимо всё,
    /// чего достигла заливка. `budget_hexes` — `hex_budget` ЖИВЫХ MP тела
    /// (`crate::logic::movepoints::spend_mp`), а не снимка начала хода. Без обхода сравнение с
    /// `budget_hexes + 1`: [`Blocker::cost`] уже считает шаг В занятый гекс, сущность «достижима»,
    /// когда ходок может встать РЯДОМ — на прыжок дешевле цены.
    #[must_use]
    pub fn accessible(&self, entity: u32, budget_hexes: u32, global: bool) -> bool {
        match self.blockers.get(&entity) {
            None => false,
            Some(blocker) => global || blocker.cost <= budget_hexes.saturating_add(1),
        }
    }

    /// `PathCalcer` (`sub_55A720`): жадный спуск по заполненному полю от `target` к
    /// `PassField::start`, инструкция в инструкцию (адреса — «точная семантика» в доке модуля).
    ///
    /// **Возвращаемое значение и порядок — выбор порта**: оригинал не различает `dist == -1`
    /// (недостижимо) и `dist == 0` (уже там) — оба возвращают пустое. Порт: `None` — недостижимо,
    /// `Some(vec![])` — `target == start`. Непустой `Some` — в порядке ДВИЖЕНИЯ (`target`
    /// последним), обратном сборке оригинала, и НИКОГДА не включает `start`. **`None` ещё и признак
    /// испорченного поля**, от которого оригинал не охраняется: скан не нашёл ничего лучше
    /// «остаться» до `d == 0` (`found == 0`) или шагов больше, чем гексов (только на ручном
    /// `PassField` с нарушенным «разница ровно 1») — тогда `None` и `debug_assert!`, а не молча
    /// оборванный путь. `grid` — та же сетка, что считала поле.
    #[must_use]
    pub fn path_to(&self, grid: &SealedGrid, target: usize) -> Option<Vec<usize>> {
        self.path_with(self.algo, grid, target)
    }

    /// Спуск оригинала (`sub_55A720`), см. [`PassField::path_to`].
    fn descend(&self, grid: &SealedGrid, target: usize) -> Option<Vec<usize>> {
        assert_eq!(
            grid.hexes.len(),
            self.hex_count,
            "PassField::path_to called with a {}-hex grid, but this field was computed against a \
             {}-hex one -- these must be the same grid",
            grid.hexes.len(),
            self.hex_count
        );
        let target_distance = self.distance(target)?;
        if target_distance == 0 {
            return Some(Vec::new());
        }
        // `dist` хранится как `i32`, спуск остаётся в этом представлении без перекодирования на
        // каждом сравнении.
        let mut d = i32::try_from(target_distance)
            .expect("distance() values come from dist entries this port never lets exceed i32");
        // `ref` оригинала — СОБСТВЕННАЯ точка старта трассы, т.е. `target`: фиксирован на весь
        // спуск, не переякоривается по мере ухода (`sub_55D570` зовёт `sub_55A720(x, y, out, x, y)`
        // с одинаковыми парами).
        let (ref_x, ref_y) = grid
            .coords(target)
            .expect("distance() returned Some, so target is in bounds");

        // Строится от цели (порядок оригинала), в конце один раз разворачивается в порядок движения.
        let mut from_target = Vec::new();
        let mut current = target;
        let (mut x, mut y) = (ref_x, ref_y);
        loop {
            // `0x55A785`: пишется в НАЧАЛЕ внешнего цикла, до скана.
            from_target.push(current);
            // Охрана от зацикливания: настоящее поле не может требовать больше шагов, чем гексов
            // (что значит срабатывание — в доке метода).
            if from_target.len() > self.dist.len() {
                debug_assert!(
                    false,
                    "path_to walked more steps than the field has hexes -- broken field invariant"
                );
                return None;
            }

            // `best` стартует КАК текущий центр (`0x55A77F`/`0x55A782`): шаг в сторону на том же
            // уровне принимается, только если СТРОГО ближе к `ref`, чем остаться на центре.
            let mut best = Candidate {
                index: current,
                x,
                y,
            };
            let mut moved = false;

            for dir in 0..EDGES {
                let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                    continue;
                };
                let Some(qi) = grid.index(nx, ny) else {
                    continue;
                };
                let nd = self.dist[qi];
                if nd == -1 {
                    continue;
                }
                if nd + 1 == d {
                    // Строгий спуск (`0x55a831`/`0x55a833`): БЕЗУСЛОВНОЕ принятие без
                    // геометрического сравнения; `d` падает до `nd` сразу (`0x55a869`), и ПОЗДНЕЕ
                    // направление этого же скана судится по более низкому порогу.
                    best = Candidate {
                        index: qi,
                        x: nx,
                        y: ny,
                    };
                    d = nd;
                    moved = true;
                    if d == 0 {
                        // `0x55a7c4`: сам скан направлений ломается, как только `d` дошёл до 0.
                        break;
                    }
                    continue;
                }
                if nd == d {
                    // Ничья против ТЕКУЩЕГО best (центр или ранее принятый кандидат), строго `<`
                    // (`0x55a861 jge` отвергает на `>=`: точная ничья сохраняет ранний выбор).
                    let candidate_sq = sq_dist(nx, ny, ref_x, ref_y);
                    let best_sq = sq_dist(best.x, best.y, ref_x, ref_y);
                    if candidate_sq < best_sq {
                        best = Candidate {
                            index: qi,
                            x: nx,
                            y: ny,
                        };
                        moved = true;
                    }
                }
            }

            if !moved {
                // `found == 0` (`0x55a89e`): почему `None` вместо «остановиться с частичным
                // вектором» оригинала — в доке метода.
                debug_assert!(
                    false,
                    "path_to found no descent step with d > 0 -- broken field invariant"
                );
                return None;
            }
            current = best.index;
            x = best.x;
            y = best.y;
            if d == 0 {
                // `0x55a8b2`: дошли до гекса `start`; как у оригинала, он не пишется.
                break;
            }
        }
        from_target.reverse();
        Some(from_target)
    }
}

/// Квадрат расстояния в сырых координатах смещения сетки `(x, y)` — НЕ гекс-метрика (на odd-r
/// раскладке шаг гекса не равен одному смещению во всех направлениях). `sqDist` оригинала работает
/// на тех же координатах смещения, что отдаёт
/// [`crate::logic::grid::Grid::coords`], без перехода через [`hex::hex_to_world`] — подтверждено
/// дизассемблером `sub_55A720`.
fn sq_dist(ax: usize, ay: usize, bx: usize, by: usize) -> i64 {
    let dx = ax as i64 - bx as i64;
    let dy = ay as i64 - by as i64;
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Grid, Hex};

    /// Как `synthetic_grid` из `hex.rs`: полностью открытая заплатка `width` x `height` с
    /// настоящими центрами, согласованными с `hex_to_world`, и нулевыми рёбрами, индексация x-major
    /// как у [`Grid::index`].
    fn open_grid(width: usize, height: usize) -> Grid {
        let mut hexes = Vec::with_capacity(width * height);
        for x in 0..width {
            for y in 0..height {
                hexes.push(Hex {
                    center: hex::hex_to_world(x, y, 0.0),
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

    fn sealed(grid: Grid) -> SealedGrid {
        SealedGrid::seal(grid)
    }

    /// Путь [`PassField::path_to`] — настоящая связная ходьба: каждая соседняя пара — соседи по сетке.
    /// Возвращает число шагов, пересекающих ребро, которое отвергло бы [`hex::edge_passable`]; ноль
    /// НЕ утверждается (см. «шаг спуска может пересечь стену» в доке модуля).
    fn walk_stats(grid: &SealedGrid, start: usize, path: &[usize]) -> usize {
        let mut previous = start;
        let mut impassable = 0usize;
        for &step in path {
            let (px, py) = grid.coords(previous).expect("previous in bounds");
            let mut found = None;
            for dir in 0..EDGES {
                if grid.neighbour(px, py, dir) == Some(step) {
                    found = Some(dir);
                    break;
                }
            }
            let dir = found.unwrap_or_else(|| {
                panic!("{step} is not a grid neighbour of {previous} ({px},{py})")
            });
            if !hex::edge_passable(&grid.hexes[previous], dir) {
                impassable += 1;
            }
            previous = step;
        }
        impassable
    }

    /// Сетка 12×12 с редкими стенами и занятыми клетками: обрыв волны не меняет то, что она обещает.
    fn lumpy_grid() -> (SealedGrid, impl Fn(usize) -> Option<u32>) {
        let mut grid = open_grid(12, 12);
        for index in (0..grid.hexes.len()).filter(|index| index % 7 == 3) {
            grid.hexes[index].costs = [100; EDGES];
        }
        (SealedGrid::seal(grid), |hex: usize| {
            (hex % 11 == 5).then_some(hex as u32)
        })
    }

    #[test]
    fn a_depth_bound_keeps_the_exact_reachable_set_within_the_limit() {
        let (grid, occupant) = lumpy_grid();
        for rings in 0..3 {
            let whole = PassField::compute_original_hull(&grid, 0, rings, &occupant);
            for limit in [0, 1, 3, 8, u32::MAX] {
                let cut = PassField::compute_hull_bounded(
                    &grid,
                    0,
                    rings,
                    Bound::Depth(limit),
                    &occupant,
                );
                assert_eq!(
                    cut.reachable(limit).collect::<Vec<_>>(),
                    whole.reachable(limit).collect::<Vec<_>>(),
                    "rings {rings}, limit {limit}"
                );
            }
        }
    }

    #[test]
    fn a_target_bound_keeps_the_exact_descent_path_to_every_reached_hex() {
        let (grid, occupant) = lumpy_grid();
        for rings in 0..3 {
            let whole = PassField::compute_original_hull(&grid, 0, rings, &occupant);
            for target in 0..grid.hexes.len() {
                let cut = PassField::compute_hull_bounded(
                    &grid,
                    0,
                    rings,
                    Bound::Target(target),
                    &occupant,
                );
                assert_eq!(
                    cut.path_to(&grid, target),
                    whole.path_to(&grid, target),
                    "rings {rings}, target {target}"
                );
            }
        }
    }

    #[test]
    fn a_straight_open_line_gets_a_monotonically_increasing_distance_field() {
        let grid = sealed(open_grid(5, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        for index in 0..5 {
            assert_eq!(field.distance(index), Some(index as u32));
        }
    }

    #[test]
    #[should_panic(expected = "out of bounds")]
    fn compute_panics_when_start_is_out_of_bounds() {
        let grid = sealed(open_grid(3, 3));
        let _ = PassField::compute(&grid, 9, |_| None);
    }

    #[test]
    fn distance_of_an_out_of_range_index_is_none() {
        let grid = sealed(open_grid(3, 3));
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.distance(999), None);
    }

    #[test]
    fn an_isolated_single_hex_grid_reaches_only_itself() {
        let grid = sealed(open_grid(1, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.distance(0), Some(0));
        assert_eq!(field.path_to(&grid, 0), Some(Vec::new()));
    }

    #[test]
    fn compute_never_treats_start_as_occupied_even_if_the_caller_says_so() {
        // Набор занятости вызывающего естественно включает тело ходящего, если он не отфильтрует:
        // это не должно быть проблемой.
        let grid = sealed(open_grid(3, 1));
        let field = PassField::compute(&grid, 0, |index| (index == 0).then_some(99));
        assert_eq!(
            field.distance(0),
            Some(0),
            "start must still have its own dist"
        );
        assert_eq!(
            field.blocker(99),
            None,
            "start must never be recorded as its own blocker"
        );
    }

    #[test]
    fn a_sealed_wall_hex_is_never_reached_and_the_wave_routes_around_it() {
        // Открытая заплатка 3x3 с СПЛОШНЫМ центральным гексом (цены >= 50 на каждом ребре):
        // запечатывание пишет 100 в обратное ребро каждого соседа, как проход загрузчика.
        let mut grid = open_grid(3, 3);
        let centre = grid.index(1, 1).unwrap();
        grid.hexes[centre].costs = [100; EDGES];
        let grid = sealed(grid);

        let start = grid.index(0, 0).unwrap();
        let target = grid.index(2, 2).unwrap();
        let field = PassField::compute(&grid, start, |_| None);

        assert_eq!(
            field.distance(centre),
            None,
            "the solid hex must stay unreached"
        );
        let path = field
            .path_to(&grid, target)
            .expect("target must still be reachable around the wall");
        assert!(
            !path.contains(&centre),
            "the routed path must not cross the sealed hex"
        );
        assert_eq!(walk_stats(&grid, start, &path), 0);
        assert_eq!(path.last(), Some(&target));
    }

    #[test]
    fn an_occupied_hex_blocks_the_wave_and_is_recorded_in_the_blocker_table() {
        // Прямая из 3 гексов: 0 -- 1 -- 2, гекс 1 занят сущностью 42.
        let grid = sealed(open_grid(3, 1));
        let occupied = grid.index(1, 0).unwrap();
        let beyond = grid.index(2, 0).unwrap();
        let field = PassField::compute(&grid, 0, |index| (index == occupied).then_some(42));

        assert_eq!(
            field.distance(occupied),
            None,
            "an occupied hex is never assigned a dist"
        );
        assert_eq!(
            field.distance(beyond),
            None,
            "nothing behind the occupant is reachable either"
        );

        let blocker = field
            .blocker(42)
            .expect("entity 42 must be recorded as a blocker");
        assert_eq!(blocker.cost, 1, "cost is dist[start] (0) + 1");
        assert_eq!(
            blocker.from, 0,
            "recorded FROM the hex the wave backed off from, not the occupied hex"
        );
    }

    #[test]
    fn the_blocker_table_never_lets_a_later_costlier_attempt_overwrite_an_earlier_one() {
        // width=2, height=3 (x-major: (0,0)=0 (0,1)=1 (0,2)=2 (1,0)=3 (1,1)=4 (1,2)=5). Сущность 7
        // занимает (0,1)=1; фронт граничит с ней в (0,0)=0 (dist 0, цена 1, ПЕРВЫЙ раунд) и (1,0)=3
        // (dist 1, цена 2, ВТОРОЙ). Тест: поздняя дорогая попытка НЕ затирает раннюю (`nd_u32 <
        // existing.cost` в `compute`).
        let grid = sealed(open_grid(2, 3));
        let start = grid.index(0, 0).unwrap();
        let occupied = grid.index(0, 1).unwrap();
        let field = PassField::compute(&grid, start, |index| (index == occupied).then_some(7));

        let blocker = field.blocker(7).expect("occupant recorded");
        assert_eq!(
            blocker.cost, 1,
            "the earlier (round-0) attempt must win, not the later (round-1) one"
        );
        assert_eq!(blocker.from, start);
    }

    #[test]
    fn reachable_cuts_off_exactly_at_dist_less_or_equal_limit() {
        let grid = sealed(open_grid(6, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        let mut within_two: Vec<usize> = field.reachable(2).collect();
        within_two.sort_unstable();
        assert_eq!(within_two, vec![0, 1, 2]);
        let mut within_zero: Vec<usize> = field.reachable(0).collect();
        within_zero.sort_unstable();
        assert_eq!(within_zero, vec![0]);
    }

    #[test]
    fn the_wave_is_not_truncated_by_any_limit() {
        // Открытая заплатка 80x80: диаметр заведомо больше любого лимита раундов будущей
        // «оптимизации» (например «стоп после 100 раундов BFS») — мутацию должен ловить сам тест, а
        // не корпусный гейт.
        let grid = sealed(open_grid(80, 80));
        let field = PassField::compute(&grid, 0, |_| None);
        let farthest = grid.index(79, 79).unwrap();
        let farthest_distance = field
            .distance(farthest)
            .expect("the flood must reach the far corner even though no caller asked for it");
        assert!(
            farthest_distance > 100,
            "sanity: the far corner is farther than both a typical move budget AND a round-count cap"
        );
        // Каждый гекс полностью открытой карты достигнут, а не только рядом со `start`.
        for index in 0..grid.hexes.len() {
            assert!(
                field.distance(index).is_some(),
                "hex {index} was never reached"
            );
        }
    }

    #[test]
    fn border_includes_hexes_exactly_on_the_limit_and_interior_hexes_next_to_a_wall() {
        // Прямая 5x1, гекс 2 запечатан сплошным (рёбра гекса 1 на восток и гекса 3 на запад
        // непроходимы). limit=3: гекс 3 ровно на лимите (всегда граница); гекс 1, хоть и внутри
        // лимита (dist 1), граничит с запечатанным гексом 2, `passable < 6` — тоже граница.
        let mut grid = open_grid(5, 1);
        let wall = grid.index(2, 0).unwrap();
        grid.hexes[wall].costs = [100; EDGES];
        let grid = sealed(grid);
        let field = PassField::compute(&grid, 0, |_| None);

        let mut border = field.border(&grid, 3, |_| None);
        border.sort_unstable();
        let hex1 = grid.index(1, 0).unwrap();
        assert!(border.contains(&hex1), "hex 1 borders the sealed wall");
        assert!(
            !border.contains(&wall),
            "the sealed hex itself is unreached, not a border hex"
        );
    }

    #[test]
    fn border_respects_occupancy_the_same_way_the_flood_does() {
        let grid = sealed(open_grid(4, 1));
        let occupied = grid.index(2, 0).unwrap();
        let occupant = move |index: usize| (index == occupied).then_some(1u32);
        let field = PassField::compute(&grid, 0, occupant);
        let border = field.border(&grid, 5, occupant);
        let hex1 = grid.index(1, 0).unwrap();
        assert!(
            border.contains(&hex1),
            "hex 1 borders the occupied hex, so it is not fully interior"
        );
    }

    #[test]
    fn accessible_is_false_for_an_entity_the_flood_never_met() {
        let grid = sealed(open_grid(3, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        assert!(!field.accessible(123, 999, false));
        assert!(
            !field.accessible(123, 999, true),
            "global must not manufacture a hit the blocker table never recorded"
        );
    }

    #[test]
    fn accessible_uses_budget_plus_one_because_cost_already_counts_the_entry_step() {
        let grid = sealed(open_grid(3, 1));
        let occupied = grid.index(1, 0).unwrap();
        let field = PassField::compute(&grid, 0, |index| (index == occupied).then_some(9));
        // blocker.cost == 1 (dist[start] 0 + 1).
        assert!(field.accessible(9, 0, false), "budget 0, cost 1 == 0 + 1");
        // Бюджет на гекс МЕНЬШЕ cost - 1 должен проваливаться.
        let far_grid = sealed(open_grid(6, 1));
        let far_occupied = far_grid.index(5, 0).unwrap();
        let far_field =
            PassField::compute(&far_grid, 0, |index| (index == far_occupied).then_some(9));
        // blocker.cost == 5 (dist[start..4] 4 + 1).
        assert!(far_field.accessible(9, 4, false), "cost 5 == budget 4 + 1");
        assert!(
            !far_field.accessible(9, 3, false),
            "cost 5 > budget 3 + 1 (4)"
        );
    }

    #[test]
    fn accessible_budget_at_u32_max_does_not_overflow() {
        let grid = sealed(open_grid(3, 1));
        let occupied = grid.index(1, 0).unwrap();
        let field = PassField::compute(&grid, 0, |index| (index == occupied).then_some(9));
        assert!(field.accessible(9, u32::MAX, false));
    }

    #[test]
    fn accessible_global_short_circuits_the_budget_check_but_still_needs_a_recorded_blocker() {
        let grid = sealed(open_grid(6, 1));
        let occupied = grid.index(5, 0).unwrap();
        let field = PassField::compute(&grid, 0, |index| (index == occupied).then_some(9));
        assert!(
            field.accessible(9, 0, true),
            "global must waive the budget entirely once the entity is a recorded blocker"
        );
    }

    #[test]
    fn path_to_an_unreachable_target_is_none() {
        let mut grid = open_grid(3, 1);
        // Запечатать гекс 1 сплошным, чтобы гекс 2 стал заведомо недостижим от гекса 0.
        grid.hexes[1].costs = [100; EDGES];
        let grid = sealed(grid);
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.path_to(&grid, 2), None);
    }

    #[test]
    fn path_to_walks_a_straight_line_start_first_target_last() {
        let grid = sealed(open_grid(5, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        let path = field.path_to(&grid, 4).expect("reachable");
        assert_eq!(
            path,
            vec![1, 2, 3, 4],
            "movement order: first step .. target, start excluded"
        );
    }

    #[test]
    #[should_panic(expected = "must be the same grid")]
    fn path_to_panics_on_a_grid_with_a_different_hex_count() {
        let grid = sealed(open_grid(5, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        let other = sealed(open_grid(9, 1));
        let _ = field.path_to(&other, 4);
    }

    #[test]
    fn path_length_always_equals_the_targets_own_distance() {
        // Каждый шаг настоящего спуска строг, значит длина пути равна `distance(target)` — самый
        // дешёвый и сильный инвариант модуля, регрессии «пропуск гекса» или «топтание на месте»
        // нарушают его сразу.
        let grid = sealed(open_grid(9, 7));
        let field = PassField::compute(&grid, 0, |_| None);
        for target in 0..grid.hexes.len() {
            let Some(expected) = field.distance(target) else {
                continue;
            };
            let path = field.path_to(&grid, target).expect("reachable");
            assert_eq!(
                path.len() as u32,
                expected,
                "path_to({target}) returned {} steps but distance() says {expected}",
                path.len()
            );
        }
    }

    #[test]
    fn tie_break_among_equal_distance_neighbours_is_won_by_the_earlier_direction() {
        // В простом BFS-поле ищем гекс X с двумя и более настоящими предшественниками (dist ==
        // dist(X) - 1) при РАВНОМ квадрате смещения до X — сценарий ничьей `path_to`; открытые
        // сетки таких развилок полны.
        let grid = sealed(open_grid(9, 9));
        let start = grid.index(0, 0).unwrap();
        let field = PassField::compute(&grid, start, |_| None);

        let mut found: Option<(usize, usize)> = None; // (target, expected winning direction)
        'search: for x in 0..grid.width {
            for y in 0..grid.height {
                let Some(index) = grid.index(x, y) else {
                    continue;
                };
                let Some(d) = field.distance(index) else {
                    continue;
                };
                if d == 0 {
                    continue;
                }
                // (dir, sqDist-to-(x,y)) каждого настоящего предшественника в порядке направлений.
                let mut predecessors: Vec<(usize, i64)> = Vec::new();
                for dir in 0..EDGES {
                    let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                        continue;
                    };
                    let Some(qi) = grid.index(nx, ny) else {
                        continue;
                    };
                    if field.distance(qi) == Some(d - 1) {
                        predecessors.push((dir, sq_dist(nx, ny, x, y)));
                    }
                }
                if predecessors.len() < 2 {
                    continue;
                }
                let min_sq = predecessors.iter().map(|&(_, sq)| sq).min().unwrap();
                let ties = predecessors.iter().filter(|&&(_, sq)| sq == min_sq).count();
                // Первый найденный предшественник (меньший индекс) должен сам быть победителем без
                // превосходства: он достигает минимума, и хотя бы ОДНО другое направление ему ровно
                // равно, иначе это не тот сценарий.
                if predecessors[0].1 == min_sq && ties >= 2 {
                    found = Some((index, predecessors[0].0));
                    break 'search;
                }
            }
        }
        let (target, expected_dir) =
            found.expect("a 9x9 open grid must contain a genuine tied fork");
        let (tx, ty) = grid.coords(target).unwrap();
        let (ex, ey) = hex::neighbour(tx, ty, expected_dir).unwrap();
        let expected_predecessor = grid.index(ex, ey).unwrap();

        let path = field.path_to(&grid, target).expect("reachable");
        let predecessor_in_path = if path.len() >= 2 {
            path[path.len() - 2]
        } else {
            field.start()
        };
        assert_eq!(
            predecessor_in_path, expected_predecessor,
            "the earlier direction among tied-distance predecessors must win"
        );
    }

    #[test]
    fn tie_break_uses_squared_offset_distance_not_the_true_hex_metric() {
        // Регрессия на мутацию B (замена формулы смещения в `sq_dist` настоящей odd-r → аксиальной
        // гекс-дистанцией). Ожидаемый победитель считается ЗДЕСЬ своей независимой формулой, а не
        // `super::sq_dist`, чтобы мутация функции не меняла ожидание теста вместе с кодом.
        fn axial(col: i64, row: i64) -> (i64, i64) {
            (col - (row - (row & 1)).div_euclid(2), row)
        }
        fn hex_distance(a: (usize, usize), b: (usize, usize)) -> i64 {
            let (q1, r1) = axial(a.0 as i64, a.1 as i64);
            let (q2, r2) = axial(b.0 as i64, b.1 as i64);
            let (dq, dr) = (q1 - q2, r1 - r2);
            (dq.abs() + dr.abs() + (dq + dr).abs()) / 2
        }
        fn offset_sq(a: (usize, usize), b: (usize, usize)) -> i64 {
            let dx = a.0 as i64 - b.0 as i64;
            let dy = a.1 as i64 - b.1 as i64;
            dx * dx + dy * dy
        }

        // Повторяет порядково-зависимое правило `path_to` (первый предшественник строгого уровня
        // выигрывает, каждый ПОЗДНИЙ перебивает, только если СТРОГО ближе к `ref`): попарного
        // «метрика X предпочитает A над B» недостаточно — поздний кандидат вытесняет принятого, а
        // не соревнуется с произвольным.
        fn simulate_winner(
            centre: (usize, usize),
            ref_point: (usize, usize),
            predecessors_in_direction_order: &[(usize, usize)],
            distance: impl Fn((usize, usize), (usize, usize)) -> i64,
        ) -> (usize, usize) {
            let mut best = centre;
            let mut has_strict = false;
            for &candidate in predecessors_in_direction_order {
                if !has_strict {
                    best = candidate;
                    has_strict = true;
                } else if distance(candidate, ref_point) < distance(best, ref_point) {
                    best = candidate;
                }
            }
            best
        }

        // Ищем на стенах (на открытом поле метрики не расходятся: прямые соседи цели равны на
        // расстоянии 1, различаться могут лишь поздние кандидаты скана) гекс X с >= 2
        // предшественниками dist-(d-1), где порядково-зависимые симуляции двух метрик дают разных
        // победителей.
        let mut grid = open_grid(13, 13);
        for gx in 0..13 {
            for gy in 0..13 {
                if (gx * 7 + gy * 5) % 11 == 0 {
                    let index = grid.index(gx, gy).unwrap();
                    grid.hexes[index].costs[0] = 100;
                    grid.hexes[index].costs[3] = 100;
                }
            }
        }
        let grid = sealed(grid);
        let start = grid.index(0, 0).unwrap();
        let field = PassField::compute(&grid, start, |_| None);

        let mut found: Option<(usize, (usize, usize))> = None;
        'search: for x in 0..grid.width {
            for y in 0..grid.height {
                let Some(index) = grid.index(x, y) else {
                    continue;
                };
                let Some(d) = field.distance(index) else {
                    continue;
                };
                if d == 0 {
                    continue;
                }
                let mut predecessors: Vec<(usize, usize)> = Vec::new();
                for dir in 0..EDGES {
                    let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                        continue;
                    };
                    let Some(qi) = grid.index(nx, ny) else {
                        continue;
                    };
                    if field.distance(qi) == Some(d - 1) {
                        predecessors.push((nx, ny));
                    }
                }
                if predecessors.len() < 2 {
                    continue;
                }
                let offset_winner = simulate_winner((x, y), (x, y), &predecessors, offset_sq);
                let hex_winner = simulate_winner((x, y), (x, y), &predecessors, hex_distance);
                if offset_winner != hex_winner {
                    found = Some((index, offset_winner));
                    break 'search;
                }
            }
        }
        let (target, offset_winner) =
            found.expect("a 13x13 walled grid must contain an offset/hex-metric disagreement");
        let (wx, wy) = offset_winner;
        let expected_predecessor = grid.index(wx, wy).unwrap();

        let path = field.path_to(&grid, target).expect("reachable");
        let predecessor_in_path = if path.len() >= 2 {
            path[path.len() - 2]
        } else {
            field.start()
        };
        assert_eq!(
            predecessor_in_path, expected_predecessor,
            "path_to must follow the OFFSET metric's winner, not the true hex metric's"
        );
    }

    #[test]
    fn a_descent_can_settle_on_a_coincidentally_far_neighbour_within_one_scan() {
        // Подтверждённое дизассемблером свойство: `d` может упасть более чем на один уровень за
        // скан, и гекс, чей сосед по совпадению на несколько уровней ближе, может стать ИТОГОВЫМ
        // выбором — верно по дизассемблеру, выбирается лишь настоящий сосед неподвижного центра.
        // width=5, height=5: `start=(2,2)`, `p1=(3,2)` (направление 5 у X, dist 1, открытый
        // предшественник), `x=(2,3)` (прямое ребро X к `start`, направление 4, запечатано; `start`
        // совпадает по уровню через ДРУГОЙ маршрут через p1). Направление 4 сканируется раньше 5:
        // прибытие `start` сбрасывает `d` в `0`, скан ломается; итог — путь из ОДНОГО элемента
        // `[x]`, не `[p1, x]` (дизайн с фиксированным `d`) и не из ТРЁХ с `start` ложным средним
        // шагом (гибрид).
        let mut grid = open_grid(5, 5);
        let start = grid.index(2, 2).unwrap();
        let p1 = grid.index(3, 2).unwrap();
        let x = grid.index(2, 3).unwrap();
        grid.hexes[start].costs[1] = 100; // start -> x, direction 1 (start's own edge)
        let grid = sealed(grid);
        let field = PassField::compute(&grid, start, |_| None);

        assert_eq!(field.distance(p1), Some(1));
        assert_eq!(field.distance(x), Some(2));

        let path = field.path_to(&grid, x).expect("reachable");
        assert_eq!(
            path,
            vec![x],
            "the disassembly-faithful descent settles on x directly within one scan"
        );
    }

    #[test]
    fn a_descent_never_selects_a_neighbour_that_is_not_the_centres_own_neighbour() {
        // Сколько бы раз `d` ни падал за скан, принятый гекс ВСЕГДА прямой сосед центра скана — на
        // сетке с несколькими запечатанными срезками, по всем достижимым целям.
        let mut grid = open_grid(9, 9);
        for x in 0..9 {
            for y in 0..9 {
                if (x + y) % 3 == 0 {
                    let index = grid.index(x, y).unwrap();
                    // Запечатан лишь ЧАСТЬ рёбер гекса (недостаточно для `seal_solid_hexes`): он
                    // достижим другими направлениями, но даёт ровно нужного соседа «по совпадению
                    // уровня».
                    grid.hexes[index].costs[0] = 100;
                    grid.hexes[index].costs[3] = 100;
                }
            }
        }
        let grid = sealed(grid);
        let start = grid.index(0, 0).unwrap();
        let field = PassField::compute(&grid, start, |_| None);

        for target in 0..grid.hexes.len() {
            let Some(path) = field.path_to(&grid, target) else {
                continue;
            };
            let mut previous = start;
            for &step in &path {
                let (px, py) = grid.coords(previous).unwrap();
                let is_neighbour = (0..EDGES).any(|dir| grid.neighbour(px, py, dir) == Some(step));
                assert!(
                    is_neighbour,
                    "step {previous} -> {step} is not a grid neighbour"
                );
                previous = step;
            }
        }
    }

    // Ручная синтетика механизма `bar.grid` (сосед того же уровня через запечатанную стену бьёт
    // одностороннего предшественника по квадрату расстояния) не удалась: ни две геометрии, ни
    // случайный поиск по сотням конфигураций стен совпадения не дали. РЕАЛЬНОЕ вхождение
    // (`bar.grid`, один непроходимый шаг) фиксирует корпусный гейт `logic_path.rs`; синтетическую
    // сторону (падение `d` на несколько уровней) покрывает
    // `a_descent_can_settle_on_a_coincidentally_far_neighbour_within_one_scan`.

    #[test]
    #[should_panic(expected = "broken field invariant")]
    fn path_to_refuses_a_truncated_path_when_the_field_invariant_breaks() {
        // Испорченное поле (из `compute` невозможно, достижимо при десериализации): `dist` гекса 1
        // не на 1 отличается от гекса 0. Debug-сборки (и `cargo test`) паникуют через
        // `debug_assert!`, release вернул бы `None` — в любом случае не частичный путь.
        let grid = sealed(open_grid(2, 1));
        let mut field = PassField::compute(&grid, 0, |_| None);
        field.dist[1] = 5; // was 1; now nothing satisfies nd+1==d nor nd==d from hex 1's scan
        let _ = field.path_to(&grid, 1);
    }
}
