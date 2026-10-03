//! Поиск пути по [`SealedGrid`]: `PassFieldCalcer` / `PathCalcer` / `AccessibilityCalcer` оригинала
//! как ОДНА структура ([`PassField`]) с тремя запросами только на чтение — оригинал и есть одно
//! волновое поле, заполняемое раз и читаемое тремя способами.
//! Ни A*, ни очереди с приоритетом, ни раннего выхода — см. «почему не что-то умнее» перед любым
//! изменением. Основания для каждого адреса — `recon/annotations/kdgame.jsonl`.
//!
//! # Конвейер и надёжность оснований каждой стадии
//!
//! ```text
//! PassFieldCalcer (sub_55A080) -> floods a distance field over the WHOLE map, BFS by levels
//! PathCalcer      (sub_55A720) -> descends the ALREADY-FILLED field from a target back to a start
//! AccessibilityCalcer (sub_530530) -> reads the "what did the wave hit" table the flood built
//! ```
//! **`sub_55A080` (заливка) — только псевдокод Hex-Rays** (заметка рекона `partial`, «Hex-Rays
//! only, not disassembled»); [`PassField::compute`] воспроизводит его буквально, но x86-инструкции
//! никто не проходил.
//! **`sub_55A720` (спуск) дизассемблирован целиком** (адреса — в доке [`PassField::path_to`]), его
//! семантика — факт, не вывод. `sub_530530` (`AccessibilityCalcer`) — только Hex-Rays.
//! [`PassField::compute`] — первая стадия, [`PassField::path_to`] — вторая,
//! [`PassField::accessible`] — третья; одно [`PassField`], потому что у оригинала один массив
//! `dist` и одна таблица блокировщиков на троих: путь и проверку досягаемости за ход считают
//! заливкой один раз.
//!
//! # Почему не A*, не очередь с приоритетом, не взвешенные рёбра (прочти до «улучшения»)
//!
//! * **Заливка — плоский невзвешенный BFS.** Внутренний цикл `sub_55A080` безусловно считает `nd =
//!   cell(p).dist + 1` для каждого проходимого шага — никогда `dist + edge_cost`. Числа `0..100` из
//!   [`super::grid::Hex::costs`] читаются ОДИН раз на ребро как булево
//!   через [`hex::edge_passable`] (`< 80` — шагнуть можно, `>= 80` — нет); весом их в
//!   дизассемблере оригинала не считает ничто. Dijkstra/A* с ценой ребра как весом нашёл бы
//!   другие кратчайшие пути на любой карте с рёбром `1..79`.
//!   Мутация `nd = dist[p] + 1 + costs[dir]` не просто меняет пути — ломает инвариант завершения
//!   [`PassField::path_to`] (`dist` гекса отличается от настоящего предшественника ровно на `1`),
//!   ради чего там и стоит охрана.
//! * **Заливка не ограничена лимитом MP.** `limit` (аргумент `sub_55A080`, уже в ГЕКСАХ:
//!   `sub_581A90` делит MP вызывающего на цену гекса до вызова) только решает, какие гексы попадут
//!   в отдельный сборник «границы» ([`PassField::border`]);
//!   само поле `cell(*).dist` пишется для каждого достижимого гекса сколь угодно далеко.
//!   [`PassField::reachable`] воспроизводит НАБЛЮДАЕМЫЙ эффект («в зоне» ⇔ `dist <= limit`)
//!   предикатом над готовым полем — поэтому у [`PassField::compute`] нет `limit`.
//!   Добавить его или остановить заливку при заполнении радиуса — «очевидная» оптимизация,
//!   которая ничего не меняет для предиката, но делает ложным
//!   [`the_wave_is_not_truncated_by_any_limit`] (tests). Заливку не ограничивать.
//! * **Очереди с приоритетом нет.** Каждый шаг стоит 1, поэтому BFS по уровням (два фронта) идёт в
//!   порядке кратчайших прыжков без неё; `swap(cur, next)` оригинала (здесь `current`/`next`) — не
//!   недостающая оптимизация, а весь алгоритм.
//!
//! # Три вещи, которые модуль НЕ воспроизводит
//!
//! 1. **Исключение по занятости.** `sub_55AC80` пускает шаг в занятый гекс, если «сторона» ходящего
//!    равна 4 (игрок) и верны `sub_576A80(occupant) && !sub_5172E0(occupant, 512)` — два предиката,
//!    семантику которых рекон не восстановил
//!    (возможно «союзник/техника» и «выведен из строя» — догадка). Замыкание `occupant` в
//!    [`PassField::compute`] блокирует гекс, о котором доложило «занят», безусловно; будущий
//!    рекон наложит исключение на замыкание вызывающего, не трогая модуль.
//! 2. **`globalFlag` `AccessibilityCalcer`** (`sub_5C3800`) принимается как `bool` в
//!    [`PassField::accessible`], а не вычисляется. Рекон (`0x5C3800`, `partial`, **Hex-Rays
//!    only**): это боевой режим наоборот — `sub_530530` гейтит `sub_5C3800() || cost <= budget +
//!    1`,
//!    так что ВНЕ БОЯ достижим любой гекс независимо от цены (на это указывали и старые
//!    `all_visible_when_moves_unlimited` / `VisMapDetails::UnlimitedMovesSpectator`).
//!    `crate::level::scene::GameScene` выводит флаг из зрения (`combat_mode`);
//!    у модуля нет дела до глобалов. [`PassField::accessible`] пока никто не зовёт — оверлей
//!    досягаемости `GameScene` применяет то же правило через
//!    `GameScene::overlay_anchor_budget_hexes` (бюджет без предела вне боя).
//! 3. **Второй вход заливки для следов в несколько гексов (техника).** `sub_55D4C0` зовёт
//!    `sub_55A3D0` через то же семейство слотов (`0x6935B8`), но строит след шире одного гекса за
//!    шаг. Реальный близкий пробел — помечен, а не молча отсутствует.
//!
//! # Двери и прочая динамическая проходимость (не здесь — только форма)
//!
//! Переключатель двери оригинала (`sub_437170`) переписывает хранимую цену ребра во время работы:
//! `open` пишет `0`, закрыто — `100`, на ОБОИХ рёбрах (своё и обратное соседа `(d+3)%6`), и
//! **открытие двери уничтожает ненулевую цену рельефа ребра**
//! (закрытие не восстанавливает — запись безусловна). Модуль этого не делает:
//! [`PassField::compute`] берёт [`SealedGrid`] как есть, вызывающий передаёт сетку с уже отражённым
//! состоянием двери (или свежую [`SealedGrid`] после переключения).
//! Замыкание `occupant` — другая половина «проходимость поставляется снаружи».
//!
//! # Что проверяется раньше при заливке: ребро или занятость? (не определено)
//!
//! [`PassField::compute`] проверяет [`hex::edge_passable`] до вызова `occupant`: гекс за закрытой
//! дверью даже не спрашивают о занятости, так что сущность там НИКОГДА не попадает в таблицу
//! блокировщиков
//! ([`PassField::accessible`] отвечает `false` для неё и при `global = true`, поскольку поиск в
//! таблице падает первым). Обратный порядок записал бы её. Псевдокод `sub_55AC80` порядок не
//! фиксирует — это произвольный выбор порта;
//! важно для боя: «можно ли атаковать охранника за дверью» — ровно вопрос [`PassField::accessible`].
//!
//! # Точная семантика спуска `PathCalcer` (подтверждено дизассемблером)
//!
//! `sub_55A720` дизассемблирована целиком; [`PassField::path_to`] воспроизводит её инструкция в
//! инструкцию, а не прежний дизайн «`d` фиксирован на весь скан» (почему он был неверен — ниже).
//! За ОДНУ итерацию внешнего цикла, скан шести соседей ТЕКУЩЕГО центра `(x, y)`:
//!
//! * **`best` стартует КАК сам центр** (`0x55A77F`/`0x55A782` — `(x, y)`), не `None`: шаг в сторону
//!   на том же уровне принимается, только если побеждает квадрат расстояния ЦЕНТРА до `ref` (на
//!   первой итерации `ref == (x, y)`, расстояние `0`, и работает лишь ветка строгого спуска).
//! * **По направлениям `0..6`**: проверка границ (`sub_533F30`, чистая, ячейку не читает); сосед
//!   ищется (`ptr < cells.end()`, [`Grid::index`](super::grid::Grid::index)); читается `dist`
//!   (`nd`); пропуск при `nd == -1`.
//! * **`nd + 1 == d`** (`0x55a831`/`0x55a833`): принять БЕЗУСЛОВНО, без геометрического сравнения с
//!   `best` (`0x55a869`: `d <- nd` сразу, до продвижения цикла). Первый дизайн порта ошибался,
//!   считая, что тут нужно сравнение.
//! * **Центр `(x, y)` на весь скан только ЧИТАЕТСЯ**: переменные (`var_10`/`var_14`) пишутся один
//!   раз в конце ВНЕШНЕГО цикла (`0x55A8A4`/`0x55A8AA`), смещения соседей считаются от одного
//!   `var_14`, перезагружаемого каждую итерацию (`0x55a88c`).
//!   Даже если `d` падает на несколько уровней за скан, каждый кандидат — настоящий
//!   геометрический сосед ОДНОГО центра, не ранее принятого кандидата.
//! * **`d` может упасть НЕСКОЛЬКО раз за скан.** После срабатывания строгой ветки следующее
//!   направление сверяется с НОВЫМ `d`; если его `dist` тоже даёт `nd + 1 == d` (редко: гекс на
//!   несколько уровней ближе центра, достижимый, только
//!   потому что прямое ребро к нему запечатано), он тоже принимается безусловно, и при `d == 0`
//!   цикл ломается (`0x55a7c4`). На реальных данных бывает
//!   (`tests::a_descent_can_settle_on_a_coincidentally_far_neighbour_within_one_scan`) — это не
//!   дефект,
//!   а буква алгоритма, и несоседа центра в путь не вставляет.
//! * **`nd == d`** (с тем `d`, что на этот момент скана): ничья — сравнить `sqDist(candidate, ref)`
//!   с `sqDist(best, ref)` (`best` — что принято в скане, центр или нет) строго `<` (`0x55a861 jge`
//!   отвергает на `>=`: точная ничья оставляет РАННИЙ выбор — меньший индекс направления).
//!   `d` при принятии не меняется (понижает его только строгий спуск); save/restore `var_18`
//!   вокруг ветки (`0x55a86f`/`0x55a87d`) — переиспользование регистров под scratch сравнения.
//! * **После полного скана**: если никто не побил центр (`found == 0`, `0x55a89e`), оригинал
//!   останавливается с частичным выводом; порт считает это признаком испорченного поля
//!   ([`PassField::path_to`]). Иначе центр переходит в `best`, и при `d == 0`
//!   внешний цикл останавливается БЕЗ повторной записи (`0x55a8b2`): гекс `start` в выход не
//!   попадает (`push_back` в НАЧАЛЕ внешнего цикла, `0x55A785`, уже записал каждый гекс, где
//!   ходок стоял).
//!
//! ## Почему первый дизайн порта (фиксированный `d`, сравнение после полного скана) был неверен
//!
//! Пока дизассемблера не было, порт считал, что `d` обязан стоять весь скан, иначе спуск
//! «перепрыгнет» гекс на уровень дальше. Синтетический пробник вроде подтверждал, но тестировал
//! ТРЕТИЙ гибрид (менять `d` И двигать центр посреди цикла),
//! которого порт не поставлял и дизассемблер не описывает. Когда центр держится неподвижным на весь
//! скан (по местам записи `var_10`/`var_14`), падение `d` садит только на соседа этого центра, и
//! страх «перепрыгнуть» не реализуется.
//! Фиксированный `d` — лишнее расхождение, а не исправление: независимое сравнение двух дизайнов по
//! всему корпусу (все пары (start, target) на 31 карте — 234 782) нашло 1 353 пары (0.58%)
//! расхождения, всегда на гекс ДЛИННЕЕ у фиксированного `d`.
//! Корпусный гейт `logic_path.rs` фиксирует итоги верного (по дизассемблеру) дизайна.
//!
//! # Следствие на реальных данных: шаг спуска может пересечь стену
//!
//! [`PassField::path_to`] не проверяет [`hex::edge_passable`] при спуске (читает ровно одно поле на
//! ячейку, `dist`, не массив цен рёбер — собственное поведение оригинала): сосед на том же уровне,
//! достигнутый маршрутом, не имеющим отношения к текущему центру,
//! может выиграть ничью у настоящего связного предшественника. **Не гипотеза, бывает в данных.** На
//! `bar.grid` при спуске к гексу 2559 (координаты `(44, 7)`) путь от самого дальнего достижимого
//! гекса считает двух соседей того же уровня: гекс 2618 (направление 1) и 2560 (направление 2).
//!
//! * Ребро 2559–2618 запечатано В ОБЕ стороны (`100`/`100`): 2618 на том же уровне чисто по
//!   совпадению, через несвязанный маршрут за стеной.
//! * Ребро 2559–2560 — настоящее рабочее **ОДНОСТОРОННЕЕ** ребро: обратное ребро 2560 к 2559
//!   (направление 5 у 2560) стоит `1` (открыто) — по нему прямая заливка и дала 2559 его `dist`, —
//!   а ребро 2559 к 2560 (направление 2) стоит `80` (закрыто, ровно [`hex::MOVE_BLOCK_THRESHOLD`]).
//!   Односторонние рёбра [`hex`] описывает как редкое (~0.19%) свойство данных; здесь оно
//!   проявилось в живой трассе.
//! * **Порядок направлений здесь не решает.** 2618 выигрывает ничью по существу: квадрат смещения
//!   до `ref` — `52` против `61` у 2560, и выиграл бы при любом порядке скана (прежняя запись
//!   «решает порядок» ошибалась).
//!
//! Корпусный гейт `logic_path.rs` ИЗМЕРЯЕТ (не валит), как часто шаг спуска пересекает непроходимое
//! ребро на всех 31 картах, фиксируя итоги: утверждать ноль значило бы утверждать ложное о верно
//! воспроизведённом алгоритме оригинала.
//!
//! [`hex`]: super::hex
//! [`Grid::index`]: super::grid::Grid::index
//! [`the_wave_is_not_truncated_by_any_limit`]: tests::the_wave_is_not_truncated_by_any_limit

use super::grid::EDGES;
use super::hex::{self, SealedGrid};
use std::collections::HashMap;

/// Запись `dword_70FFD0` — таблицы «во что упёрлась волна»: для сущности, занимающей гекс, куда
/// заливка шагнуть не смогла, — дешёвая цена входа и гекс, на котором стояла заливка, когда нашла
/// помеху.
/// Таблица оригинала — массив на 256 слотов по id сущности, сбрасываемый в `cost = -1` перед каждой
/// заливкой (`sub_55A080`); размер — деталь аллокации C++: `AccessibilityCalcer` (`sub_530530`) не
/// обходит таблицу и от ёмкости не зависит, ищет по одному id,
/// поэтому [`HashMap`] по id с «нет записи» вместо `cost == -1` поведенчески тождественен и не
/// режет уровень 256 блокирующими сущностями.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blocker {
    /// Цена ВХОДА в занятый гекс — `dist` гекса фронта плюс шаг (`nd`), а не `dist - 1` занятого
    /// гекса: занятый гекс `dist` не получает вовсе (см. заметку о занятости в
    /// [`PassField::compute`]).
    pub cost: u32,
    /// Гекс фронта, от которого волна отступила (`p`).
    /// **Подтверждено**: [ДИЗ 0x55AD0B/0x55AD12] `sub_55AC80` пишет `[ebp+8]`/`[ebp+0xc]` (свои
    /// `a2`/`a3`) в `{+4, +8}` записи, а единственный вызывающий `sub_55A080` передаёт туда
    /// РАСШИРЯЮЩИЙСЯ гекс
    /// (`sub_55AC80(from.x, from.y, into.x, into.y, dir, nd)`), не занятый. [`PassField::compute`]
    /// пишет то же `p`.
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

/// Волновое поле расстояний от одного гекса `start` плюс таблица блокировщиков, построенная
/// заливкой, — полный выход `PassFieldCalcer` (`sub_55A080`) и вход всех запросов
/// [`PassField::path_to`] / [`PassField::border`] / [`PassField::accessible`].
/// Намеренно НЕ заимствует [`SealedGrid`] (прежняя версия заимствовала): сетка уровня живёт у того
/// же долгоживущего владельца (`GameScene`), что хочет держать `PassField`, а заимствующее поле в
/// безопасном Rust самоссылочно.
/// [`PassField::path_to`] и [`PassField::border`] берут сетку параметром и сверяют с [`PassField::hex_count`]: ДРУГАЯ сетка даёт громкую панику, а не тихую бессмыслицу.
#[derive(Clone, PartialEq, Eq)]
pub struct PassField {
    /// `-1` — не достигнут (сентинел оригинала); `>= 0` — число прыжков от `start`.
    dist: Vec<i32>,
    /// Число гексов сетки, по которой посчитано поле, — не сама сетка, а чтобы поймать заведомо не ту.
    hex_count: usize,
    blockers: HashMap<u32, Blocker>,
    start: usize,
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
    /// каждый проходимый шаг стоит ровно `1`; `occupant(hex_index)` отдаёт id сущности в гексе
    /// (`None` — свободно); проходимость —
    /// [`hex::edge_passable`] по ребру УХОДЯЩЕГО гекса, как одностороннее чтение `sub_55AC80`.
    ///
    /// `start` никогда не считается занятым, что бы ни говорил `occupant` — «и это не сам ходящий»
    /// оригинала. Это обеспечено ЗДЕСЬ, а не оставлено вызывающему: его набор занятости естественно
    /// включает ходящего, и каждый вызов обязан бы отфильтровывать его
    /// (иначе первый ход записал бы собственное тело блокировщиком с ценой `1`). Занятый гекс
    /// `dist` не получает вовсе (даже цену входа) — недостижим для [`PassField::reachable`] и
    /// отсутствует в [`PassField::path_to`], как у оригинала.
    /// Что идёт раньше, `edge_passable` или `occupant`, — в доке модуля (влияет на то, записывается
    /// ли жилец за закрытой дверью блокировщиком).
    /// `occupant` зовётся до шести раз на достигнутый гекс (по разу на попытку входа), на реальной
    /// карте — десятки тысяч вызовов, держать O(1). **Не** переставлять проверку `dist[q] != -1`
    /// перед вызовом `occupant` как «пропуск лишних вызовов»:
    /// это меняет НАБЛЮДАЕМУЮ последовательность вызовов у непрозрачного (не чистого) `occupant`,
    /// который сигнатура не запрещает.
    /// Паника, если `start` — не индекс гекса `grid`: ошибка вызывающего.
    #[must_use]
    pub fn compute(
        grid: &SealedGrid,
        start: usize,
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
        while !current.is_empty() {
            for &p in &current {
                let (x, y) = grid
                    .coords(p)
                    .expect("wave-front index is always in bounds");
                let nd = dist[p] + 1;
                for dir in 0..EDGES {
                    let Some((nx, ny)) = hex::neighbour(x, y, dir) else {
                        continue;
                    };
                    let Some(q) = grid.index(nx, ny) else {
                        continue;
                    };
                    if !hex::edge_passable(&grid.hexes[p], dir) {
                        continue;
                    }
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
        }
    }

    #[must_use]
    pub fn start(&self) -> usize {
        self.start
    }

    /// Число гексов сетки, по которой посчитано поле, — проверка [`PassField::path_to`] и
    /// [`PassField::border`] на заведомо не ту сетку.
    #[must_use]
    pub fn hex_count(&self) -> usize {
        self.hex_count
    }

    /// Число прыжков от [`PassField::start`] до `index`, `None` — не достигнут (вне сетки или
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

    /// ДРУГОЙ выход той же заливки (вектор `border` в `sub_55A080`, строится при вызове оригинала с
    /// `limit`): каждый гекс в пределах `limit_hexes` прыжков от [`PassField::start`], который НЕ
    /// полностью внутренний гекс достижимой зоны — он ровно на лимите (`dist == limit_hexes`)
    /// или хоть одно из шести направлений вне сетки либо закрыто тем же правилом `canStep`, что у
    /// заливки (проходимость ребра И занятость — `sub_55AC80`, как счётчик `passable < 6`
    /// оригинала).
    ///
    /// **Это источник данных `front_grid`, подтверждено полностью дизассемблированной цепочкой
    /// вызовов**: `sub_5C1E80` пушит `a4=3`, `a3=0` и локальный выходной вектор, зовёт `sub_55C270`
    /// и отдаёт результат менеджеру оверлеев
    /// (`crate::level::grid_pass`; ctor менеджера `sub_585BB0`, рисование за кадр `sub_585D60`) слоем `1`:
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
    /// ⚠️ **`sub_546870(1, …)` в `sub_527060` у Hex-Rays — артефакт декомпилятора.** Функция
    /// аргументов не берёт: ленивый синглтон-геттер менеджера оверлеев — `if ((dword_70FD5C & 1) == 0) { … dword_70FD58 = sub_585BB0(); … } return &dword_70FD54;`;
    /// аргументы, которые Hex-Rays к ней прицепил, — пуши следующего `__thiscall` (`sub_5478C0(v5,
    /// v7)` с неопределёнными локалами). Измерено по байтам: на `0x5270ea` та же форма `push
    /// <vector>` / `push 1` / `call sub_546870` / `mov ecx, eax` / `call sub_5478C0`,
    /// так что **`sub_527060` публикует слой `1`** — по псевдокоду не видно. Прочитаны все шесть
    /// вызовов `sub_5478C0` в образе; таблица слотов — в доке
    /// `crate::level::scene::GameScene::grid_overlay_layers`.
    /// Внутри `sub_55D3B0` пуши `0x55d3fe`/`0x55d401` кладут `calcer+12` в `a9` и `calcer+8` в
    /// `a8`; в слой попадает `a8` (вектор границы, который считает этот метод), а `a9` («каждый
    /// гекс, которого коснулась волна») на этом пути `NULL`.
    /// `a4` — БИТОВАЯ МАСКА, а не счёт (Hex-Rays показал лишь `v4 & 1`): бит 0 — «записывать
    /// блокирующие сущности в таблицу `dword_70FFD0`», бит 1 — «занятый гекс блокирует, только если
    /// `*(byte*)(sub_5164E0(occupant)+8) != 0`» (фильтр видимости/активности жильца).
    /// Из 48 вызовов `sub_55C270` в бинарнике передаётся только `0` (ИИ) или `3` (игрок/UI, в том
    /// числе `sub_5C1E80`), голой `1` нет.
    ///
    /// Считается постпроходом по УЖЕ готовому полю, а не по ходу [`PassField::compute`] (как у
    /// оригинала): всё, от чего зависит (`dist`, [`hex::edge_passable`], `occupant`), статично, и
    /// МНОЖЕСТВО одинаково, а порядок обнаружения — нет
    /// (здесь по возрастанию индекса, не в порядке push оригинала). Кому нужно множество, разницы
    /// нет; зависящему от порядка метод не годится. По построению опционален: платит только
    /// позвавший.
    /// `occupant` — ТОТ ЖЕ предикат, что в [`PassField::compute`], построившем `self` (у замыкания
    /// нет стабильной личности — вызывающий передаёт заново). `grid` — та же сетка (проверка по
    /// [`PassField::hex_count`]).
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

    /// `AccessibilityCalcer` (`sub_530530`): считается ли `entity` — жилец, которого заливка
    /// встретила и записала в таблицу блокировщиков, — «достижимой настолько», чтобы
    /// взаимодействовать (атаковать, говорить) при бюджете `budget_hexes`.
    /// Пример: `field.accessible(entity_id, /* budget_hexes */ 5, /* global */ true)`.
    /// `false`, если заливка сущность не записала (не была рядом ни с одним гексом, достигнутым
    /// волной — `cost != -1` оригинала). Иначе `global` — `sub_5C3800`, т.е. **НЕ в бою** (док
    /// модуля; `combat_mode` у `GameScene` — его отрицание) —
    /// полностью обходит проверку бюджета: вне боя достижимо всё, что заливка вообще достигла, как
    /// бы далеко. `budget_hexes` — это `hex_budget` ЖИВЫХ MP тела
    /// (`crate::logic::movepoints::spend_mp` держит баланс падающим по ходу), а не снимка начала
    /// хода.
    /// Без обхода оригинал сравнивает с `budget_hexes + 1`, поскольку [`Blocker::cost`] уже считает
    /// шаг В занятый гекс: сущность «достижима», когда ходок может встать на гекс РЯДОМ с ней — на
    /// прыжок дешевле записанной цены.
    #[must_use]
    pub fn accessible(&self, entity: u32, budget_hexes: u32, global: bool) -> bool {
        match self.blockers.get(&entity) {
            None => false,
            Some(blocker) => global || blocker.cost <= budget_hexes.saturating_add(1),
        }
    }

    /// `PathCalcer` (`sub_55A720`): жадный спуск по уже заполненному полю от `target` к
    /// [`PassField::start`], инструкция в инструкцию (вывод и адреса — «точная семантика» в доке
    /// модуля).
    ///
    /// **Возвращаемое значение и порядок — выбор порта**: оригинал не различает `dist == -1`
    /// (недостижимо) и `dist == 0` (уже там) — оба возвращаются, ничего не записав. Порт различает:
    /// `None` — недостижимо, `Some(vec![])` — `target == start` (нулевой путь).
    /// Непустой `Some` — в порядке ДВИЖЕНИЯ (первый гекс для шага первым, `target` последним),
    /// обратном порядку сборки оригинала (`target -> ... -> перед start`), и (как у оригинала)
    /// НИКОГДА не включает `start`.
    /// **`None` ещё и признак испорченного поля**, от которого оригинал не охраняется: скан не
    /// нашёл ничего лучше «остаться» до `d == 0` (`found == 0` — оригинал останавливается и отдаёт
    /// частичный несвязный вектор) или шагов больше, чем гексов
    /// (у настоящего BFS-поля невозможно; только на ручном/испорченном [`PassField`], например
    /// после опыта с взвешенной ценой, ломающего инвариант «разница ровно 1») — метод возвращает
    /// `None` и поднимает `debug_assert!`, а не отдаёт путь, молча оборванный до `start`.
    /// `grid` — та же сетка, по которой считалось поле (почему параметр, а не поле, — док [`PassField`]).
    #[must_use]
    pub fn path_to(&self, grid: &SealedGrid, target: usize) -> Option<Vec<usize>> {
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
/// [`super::grid::Grid::coords`], без перехода через [`hex::hex_to_world`] — подтверждено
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

    #[test]
    fn a_straight_open_line_gets_a_monotonically_increasing_distance_field() {
        let grid = sealed(open_grid(5, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        for index in 0..5 {
            assert_eq!(field.distance(index), Some(index as u32));
        }
    }

    #[test]
    fn start_equals_target_has_distance_zero() {
        let grid = sealed(open_grid(3, 3));
        let field = PassField::compute(&grid, 4, |_| None);
        assert_eq!(field.distance(4), Some(0));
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
        // занимает (0,1)=1; два гекса фронта граничат с ней: (0,0)=0 с dist 0 (цена попытки 1,
        // ПЕРВЫЙ раунд BFS) и (1,0)=3 с dist 1 (цена 2, ВТОРОЙ раунд).
        // Внутри раунда `nd` общий, поэтому поздняя попытка имеет РАВНЫЙ или БОЛЬШИЙ `nd`, и
        // сравнение `nd_u32 < existing.cost` в `PassField::compute` сохраняет лишь ПЕРВУЮ попытку;
        // «дешевейшая» совпадает с ней, потому что порядок раундов и цен совпадает.
        // Тест фиксирует: поздняя дорогая попытка НЕ затирает раннюю — свойство, важное для
        // `AccessibilityCalcer`.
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
        // Достаточно большая открытая заплатка: диаметр заведомо превышает не только бюджет хода,
        // но и любой вероятный лимит раундов будущей «оптимизации» (например «стоп после 100
        // раундов BFS» — мутацию этот тест обязан ловить сам, не только корпусным гейтом;
        // у 80x80 диаметр заведомо больше 100). Даже если вызывающий спросит `reachable(2)`, поле
        // обязано нести настоящие расстояния далеко за пределами.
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
    fn path_to_the_start_itself_is_an_empty_but_present_path() {
        let grid = sealed(open_grid(3, 1));
        let field = PassField::compute(&grid, 0, |_| None);
        assert_eq!(field.path_to(&grid, 0), Some(Vec::new()));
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
        // Ищем в настоящем простом BFS-поле (без вручную посчитанных координат) гекс X с двумя и
        // более направлениями-настоящими предшественниками (dist == dist(X) - 1) при РАВНОМ
        // квадрате смещения до самого X — сценарий, ради которого есть ничья `path_to`.
        // Открытые сетки без препятствий всегда содержат такие развилки.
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

        // Прогоняет то же порядково-зависимое правило, что `path_to` (первый предшественник
        // строгого уровня выигрывает целиком, каждый ПОЗДНИЙ перебивает, только если СТРОГО ближе к
        // `ref`, чем текущий best, при заданной метрике): попарное «метрика X предпочитает A над B»
        // недостаточно — поздний кандидат лишь вытесняет уже принятое, а не соревнуется с
        // произвольным другим.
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

        // Ищем на стенах (открытое поле стабильно не расходится между метриками: каждый прямой
        // сосед цели свежей трассы равен на расстоянии 1, различиться может лишь второй и поздние
        // кандидаты скана, а для них нужны настоящие препятствия)
        // гекс X с >= 2 настоящими предшественниками dist-(d-1), где полные порядково-зависимые
        // симуляции двух метрик расходятся в итоговом победителе.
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
        // Фиксирует подтверждённое дизассемблером свойство: `d` может упасть более чем на один
        // уровень за скан — гекс, чей сосед по чистому совпадению на несколько уровней ближе
        // (возможно, только потому что прямое ребро запечатано, а оба достижимы несвязными
        // маршрутами),
        // может быть ИТОГОВЫМ выбором скана, и это ВЕРНО по дизассемблеру, а не тот «пропуск
        // гекса», которого боялся первый дизайн: выбирается только настоящий геометрический сосед
        // неподвижного центра.
        // width=5, height=5: `start=(2,2)`, `p1=(3,2)` (направление 5 у X, dist 1, настоящий
        // открытый предшественник), `x=(2,3)` (прямое ребро X к `start`, направление 4, запечатано
        // — `start` совпадает по уровню лишь через ДРУГОЙ маршрут заливки через p1).
        // Направление 4 (start) сканируется раньше направления 5 (p1) и до 5 дело не доходит:
        // прибытие `start` сбрасывает `d` в `0`, скан ломается; верный по дизассемблеру итог — путь
        // из ОДНОГО элемента `[x]`, не `[p1, x]` (прежний осторожный дизайн с фиксированным `d`)
        // и точно не из ТРЁХ элементов с `start` как ложным средним шагом (гибрид «менять d И
        // двигать центр»).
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
        // Свойство, на котором стоит «почему первый дизайн был неверен»: сколько бы раз `d` ни
        // падал за скан, окончательно принятый гекс ВСЕГДА прямой сосед центра скана — проверено на
        // сетке, нарочно скроенной под многоуровневые падения (несколько запечатанных срезок), по
        // всем достижимым целям.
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

    // Ручная синтетика точного механизма `bar.grid` (сосед того же уровня через запечатанную стену
    // бьёт настоящего одностороннего предшественника по квадрату расстояния) пробовалась и
    // отброшена: две геометрии не воспроизвели совпадения уровней,
    // а случайный поиск по сотням конфигураций стен не нашёл ни одной — совпадение достаточно
    // редко, чтобы требовать настоящей структурной геометрии уровня. Корпусный гейт `logic_path.rs`
    // фиксирует РЕАЛЬНОЕ вхождение (`bar.grid`, ровно один непроходимый шаг) золотым числом;
    // это и сильнее, и в духе крейта (зависимости от реальных данных вне юнит-тестов `src/**`).
    // Синтетическую сторону того же свойства (падение на несколько уровней за скан) надёжно
    // покрывает `a_descent_can_settle_on_a_coincidentally_far_neighbour_within_one_scan`.

    #[test]
    #[should_panic(expected = "broken field invariant")]
    fn path_to_refuses_a_truncated_path_when_the_field_invariant_breaks() {
        // Ручное испорченное поле (из `PassField::compute` невозможно, но достижимо при
        // десериализации или иной сборке): `dist` гекса 1 не отличается от `dist` гекса 0 ровно на
        // 1, чем ломается инвариант спуска. Debug-сборки (включая тесты) поднимают `debug_assert!`
        // и паникуют громко;
        // release вернул бы `None` — в любом случае не частичный/неверный путь. Тест фиксирует
        // debug-поведение, реально выполняемое `cargo test`.
        let grid = sealed(open_grid(2, 1));
        let mut field = PassField::compute(&grid, 0, |_| None);
        field.dist[1] = 5; // was 1; now nothing satisfies nd+1==d nor nd==d from hex 1's scan
        let _ = field.path_to(&grid, 1);
    }
}
