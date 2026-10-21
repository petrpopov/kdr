//! ЭКРАННАЯ половина движка слотов: превращает [`SlotTable`] и живой [`Inventory<Carried>`] тела в
//! пиксельные прямоугольники и пути иконок для `interface_overlay` и отвечает на «что под этим
//! пикселем» при клике. [`crate::logic::slots`] — движок (сетка, вместимость, предикат приёма),
//! проверенный золотыми таблицами; здесь только вызовы: [`SlotDef::grid`], [`Grid::place`],
//! [`Grid::pixel_to_cell`]/[`Grid::cell_is_open`].
//!
//! # Две вещи, которых [`crate::logic::slots`] дать не может
//!
//! * **Порядок, в котором предметы ПРЕДЛАГАЮТСЯ [`Grid::place`]**, когда несколько делят сетку
//!   группы, — `order_for_grid`, `sub_5B2190`; движок ставит по одному и о соседях не знает.
//! * **Путь иконки** ([`icon_path`]) — НОВЫЙ столбец (`item_shader`, не `item_model`; исправленный
//!   док [`crate::level::hud`]).
//!
//! # Четыре прохода `sub_5B2190` и один бит, который порт не выполнит буквально
//!
//! Оригинал раскладывает человеческую группу хранения четырьмя проходами по ОДНОМУ списку: сперва
//! тип `1` (огнестрел), затем `4` (граната), затем `32`, затем остальное. Дизассемблирован ПОРЯДОК
//! проходов, не порядок скана внутри (`order_for_grid`). `32` — один из четырёх битов, которые
//! [`crate::logic::slots::Kind::Handheld`] сворачивает в `256` (док [`crate::logic::slots`]); поэтому
//! [`crate::logic::slots::kind_of`] никогда не ответит `32`, и ТРЕТИЙ проход ключуется по
//! [`crate::logic::slots::kind::HANDHELD`] (`256`) — представителю, принятому по крейту, а не по литералу
//! `32`, которого ни одно [`crate::logic::carried::Carried`] не даёт.

use crate::logic::carried::Carried;
use crate::logic::death::Inventory;
use crate::logic::items::ItemTables;
use crate::logic::slots::{
    self, CellRect, Decorator, Grid, ItemFacts, Placed, SlotDef, SlotTable, StrategyDef, Taker,
};
use std::collections::BTreeMap;

/// `Pictures/Interface/Inventory/wrong_image.tga`, 320×240 — показывается для предмета, чья иконка
/// не разрешилась ([`icon_path`]).
pub const WRONG_IMAGE: &str = "pictures/interface/inventory/wrong_image.tga";

/// Один предмет, уже размещённый в сетке своей группы, — геометрия для `interface_overlay` и
/// разрешения кликов.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotItem {
    /// Какой записи [`SlotLayout::groups`] принадлежит предмет — позиция, которую дал строке
    /// [`SlotLayout::build`]; совпадает с индексом строки таблицы, пока каждая привязанная строка
    /// разрешается (производство: каждая запись
    /// [`crate::logic::slots::INVENTORY_SLOT_BINDINGS`]/[`crate::logic::slots::TRADE_SLOT_BINDINGS`] называет
    /// строку, которая в таблице есть).
    pub group: usize,
    /// Индекс, из которого предмет ПРОЧИТАН: слот [`Inventory<Carried>`] для человеческой группы
    /// хранения ([`StrategyDef::group`] — `Some`) или позиция в срезе `ground`, переданном
    /// [`SlotLayout::build`] (группы `None` — пол и прилавок, которые [`Inventory`] порта вовсе не
    /// моделирует).
    pub inventory_slot: usize,
    /// Ячейка, на которую лёг его левый верхний угол.
    pub cell: Placed,
    /// Ширина × высота в КЛЕТКАХ — [`crate::logic::slots::footprint`].
    pub footprint: (i32, i32),
    /// `[left, top, right, bottom]` в тех же авторских пикселях, что [`SlotDef::region`].
    pub rect: [i32; 4],
    /// Логический путь картинки — [`icon_path`], либо [`WRONG_IMAGE`], когда он отвечает `None`.
    pub icon: String,
    /// Цифра-подпись количества на иконке — ответ [`count_label`], пересобирается с раскладкой
    /// каждый кадр; пуста для каждого класса, которого `switch` оригинала не называет.
    pub count: String,
}

/// Одна строка таблицы слотов, разложенная: определение, разрешённая стратегия, заполненная сетка,
/// что легло и что нет.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotGroupView {
    pub def: SlotDef,
    /// Ответ [`crate::logic::slots::strategy_for_id`] с переопределением декоратора привязки поверх, когда
    /// его дал [`SlotLayout::build`]: так экран перекрашивает `S_HANDS` (`Decorator::Unloading`), а
    /// выбор фабрики остаётся у остальных строк ([`crate::logic::slots::INVENTORY_SLOT_BINDINGS`]).
    pub strategy: StrategyDef,
    /// Заполненная сетка — [`SlotDef::grid`] плюс каждый [`SlotItem`] этого вида.
    pub grid: Grid,
    pub items: Vec<SlotItem>,
    /// Индексы (пространство [`SlotItem::inventory_slot`]), которые нигде не влезли в сетку группы.
    /// Оригинал отдаёт их на землю (`sub_53DD60` через `sub_5B0650`); порт ЗДЕСЬ этого не делает,
    /// лишь не теряет их молча.
    pub overflow: Vec<usize>,
    /// Прокрутка неограниченной полки в КЛЕТКАХ, `<= 0` — минус номер первого видимого столбца
    /// (`slot+0x20` оригинала, {ДИЗ `sub_485F60`}); у прочих групп `0`. Ставит
    /// [`SlotLayout::scroll_ground`]: рамки предметов уже сдвинуты, [`SlotLayout::hit`] вычитает её
    /// из клетки под курсором.
    pub scroll: i32,
}

/// Все группы экрана в порядке, в каком их дал [`SlotLayout::build`], — это порядок рисования и,
/// значит, обратный порядок проверки попадания [`SlotLayout::hit`].
#[derive(Debug, Clone, PartialEq)]
pub struct SlotLayout {
    pub groups: Vec<SlotGroupView>,
}

/// На что попал пиксель экрана.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotHit {
    Item {
        group: usize,
        item: usize,
    },
    Cell {
        group: usize,
        cell: (i32, i32),
        open: bool,
    },
}

/// Где предмет лежит в сетке, ПОКА ЭКРАН ОТКРЫТ — то, что в оригинале держит объект вида, а не
/// модель предмета. **Доказано дизассемблером** ({ДИЗ} `0x48436C–0x48437C`): координата ячейки
/// живёт в перетаскиваемом объекте вида по `+8`/`+0x0C`, а модель
/// (`sub_520630`/`sub_516F50`/`sub_51F670`) знает только группу и номер слота. Объект вида
/// существует, пока открыт экран. **Вывод порта**: ручное выравнивание переживает КАДР, но не
/// закрытие экрана; контракт — карта `(группа, слот) -> ячейка`, которую заполняет сброс
/// ([`crate::logic::slot_drag::drop_into`]) и обнуляет открытие экрана ([`Self::clear`]). ⚠️ Ключ —
/// ПАРА: индекс группы берётся из той же раскладки ([`SlotLayout::groups`]) и стабилен, пока список
/// привязок не менялся ([`SlotItem::group`]). В [`crate::logic::carried::Carried`] координату класть
/// нельзя: у оригинала её там нет, и переложенный предмет не должен тащить чужую ячейку.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CellMemory {
    cells: BTreeMap<(usize, usize), Placed>,
}

impl CellMemory {
    /// Пустая память — раскладка строится целиком first-fit'ом.
    #[must_use]
    pub fn new() -> Self {
        Self {
            cells: BTreeMap::new(),
        }
    }

    /// Запомнить, что предмет из слота `slot` группы `group` лежит углом в `cell`.
    /// Зовётся ПОСЛЕ успешного сброса — `sub_484E00` (`0x484E00`) кладёт предмет ровно в заданную
    /// ячейку, и она становится тем, что помнит объект вида до конца сеанса экрана.
    pub fn remember(&mut self, group: usize, slot: usize, cell: Placed) {
        self.cells.insert((group, slot), cell);
    }

    /// Забыть ячейку — предмет ушёл со слота (взят на курсор, продан, выброшен).
    /// Без этого слот, освободившийся под другим предметом, унаследовал бы чужую координату; у
    /// оригинала объект вида в этот момент уничтожается (`sub_485130` вынимает предмет из группы
    /// немедленно, [`crate::logic::slot_drag::take`]).
    pub fn forget(&mut self, group: usize, slot: usize) {
        self.cells.remove(&(group, slot));
    }

    /// Что память знает про пару `(группа, слот)`; `None` — ничего, предмет пойдёт обычным first-fit'ом.
    #[must_use]
    pub fn cell(&self, group: usize, slot: usize) -> Option<Placed> {
        self.cells.get(&(group, slot)).copied()
    }

    /// `SlotStrategy::Fill` (`sub_5B2190`, `0x5B2190`): экран открыт заново — раскладка строится с
    /// нуля, всё, что игрок выравнивал руками, теряется.
    /// ⚠️ **Тело `sub_5B2190` дизассемблером НЕ прочитано.** Разведка доказала только ПОРЯДОК
    /// четырёх проходов по типам (`order_for_grid`) и что он зовётся при открытии экрана; порт
    /// воспроизводит КОНТРАКТ («открытие экрана раскладывает заново»), а не текст.
    pub fn clear(&mut self) {
        self.cells.clear();
    }

    /// Запомнить ячейку КАЖДОГО предмета раскладки, лежащего в группе с хранилищем (кроме однопредметных слотов). Зовётся перед кликом по экрану: оригинал держит место каждого предмета в его объекте вида, пока экран открыт, и соседи не переезжают, когда один предмет взяли или положили. Без этого предметы без записи раскладывались заново каждый кадр и могли не влезть вокруг переложенного — и пропадали из виду, пока не освободится место.
    pub fn pin_all(&mut self, layout: &SlotLayout) {
        for (group, view) in layout.groups.iter().enumerate() {
            if view.strategy.group.is_none()
                || view.grid.capacity_mode() == slots::Capacity::OneItem
            {
                continue;
            }
            for item in &view.items {
                self.cells.insert((group, item.inventory_slot), item.cell);
            }
        }
    }

    /// Забыть все ячейки группы `group` — её слоты переписаны заново (укладка YOLO), и старые номера ничего не значат.
    pub fn forget_group(&mut self, group: usize) {
        self.cells.retain(|&(owner, _), _| owner != group);
    }

    /// Ничего не запомнено — [`SlotLayout::build_with_memory`] тогда в точности равен [`SlotLayout::build`].
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Копия памяти только с группами `>= offset`, номера сдвинуты на `offset` вниз. ⛔ **ЧИСТО
    /// портовая сантехника, у оригинала ни соответствия, ни адреса.** `TradeScreen` собирает
    /// раскладку ДВУМЯ вызовами [`SlotLayout::build_with_memory`] (прилавок — список товаров,
    /// карманы — живой [`Inventory`]), затем склеивает группы и перенумеровывает (`trade_layout` в
    /// [`crate::level::scene`]); память живёт в СКЛЕЕННОЙ нумерации, второму вызову нужна своя.
    #[must_use]
    pub fn rebased(&self, offset: usize) -> CellMemory {
        CellMemory {
            cells: self
                .cells
                .iter()
                .filter_map(|(&(group, slot), &cell)| {
                    group.checked_sub(offset).map(|local| ((local, slot), cell))
                })
                .collect(),
        }
    }
}

impl SlotLayout {
    /// Разложить каждую привязанную группу: `table.get(name)` — геометрия,
    /// [`crate::logic::slots::strategy_for_id`] — хранилище, затем [`Grid::place`] по одному предмету в
    /// порядке `order_for_grid`. Привязка, чьё имя таблица не несёт или чей `id` не отвечает ни
    /// одна стратегия, пропускается, а не паникует (производственные вызывающие —
    /// [`crate::logic::slots::INVENTORY_SLOT_BINDINGS`]/ [`crate::logic::slots::TRADE_SLOT_BINDINGS`] — сюда не
    /// попадают, гейт `tests/logic_slots.rs`). ⚠️ **Ветка `Capacity::OneItem` у [`Grid::place`] не
    /// помечает ячейку занятой** — лишь проверяет «вся ли сетка `CELL_FREE`»; безопасно ТОЛЬКО
    /// потому, что каждая `one_item` привязана к группе с ровно одним слотом [`Inventory`]
    /// (`S_HANDS`/`S_BODY`/`S_HEAD`; второй предмет отвергнет [`Inventory::insert`]). Цикл на эту
    /// гарантию не полагается: ВТОРОЙ предмет `OneItem`-сетки сам уходит в `overflow` без второго
    /// вызова [`Grid::place`], который снова ответил бы `Some`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn build(
        table: &SlotTable,
        bindings: &[(&str, u8, Option<Decorator>)],
        inventory: &Inventory<Carried>,
        ground: &[Carried],
        tables: &ItemTables,
    ) -> SlotLayout {
        Self::build_with_memory(
            table,
            bindings,
            inventory,
            ground,
            tables,
            &CellMemory::new(),
        )
    }

    /// То же, что [`Self::build`], но ячейки, которые игрок уже назначил руками, СОХРАНЯЮТСЯ —
    /// `sub_484E00` (`0x484E00`): при ненулевой желаемой позиции оригинал прыгает прямо в
    /// `sub_486600` и кладёт предмет ровно туда, не сканируя группу. Два прохода по каждой группе:
    /// 1. предметы, для которых `memory` знает ячейку, она свободна И предмет влезает
    ///    ([`Grid::fits`]) — встают туда, ячейки помечаются ([`Grid::fill_rect`]); [`Grid::place`]
    ///    не зовётся, как `sub_486600` не зовёт скан;
    /// 2. остальные — first-fit ([`Grid::place`]) в порядке `order_for_grid`; предмет с занятой
    ///    или не влезшей запомненной ячейкой попадает сюда, память НЕ чистится (её перезапишет
    ///    следующий успешный сброс).
    ///
    /// Порядок [`SlotGroupView::items`] не меняется (порядок `order_for_grid`): от него зависят
    /// индексы, которыми [`Self::hit`] отвечает. ⚠️ [`slots::Capacity::OneItem`]-сетки память
    /// ИГНОРИРУЮТ: позиция всегда `(0, 0)`, а пометка занятой изменила бы примитив, который её
    /// сознательно не ставит. ⚠️ **Тело `sub_486600` дизассемблером НЕ прочитано.** Доказан вход
    /// ({ДИЗ} `0x484E00–0x484E42`: «если желаемая позиция != 0 → jmp `sub_486600`») и что скана по
    /// группе нет; порт воспроизводит КОНТРАКТ («кладёт в заданную ячейку либо отказывает»), а не
    /// текст.
    #[must_use]
    pub fn build_with_memory(
        table: &SlotTable,
        bindings: &[(&str, u8, Option<Decorator>)],
        inventory: &Inventory<Carried>,
        ground: &[Carried],
        tables: &ItemTables,
        memory: &CellMemory,
    ) -> SlotLayout {
        let mut groups: Vec<SlotGroupView> = Vec::with_capacity(bindings.len());
        for &(name, id, decorator_override) in bindings {
            let Some(def) = table.get(name) else { continue };
            let Some(mut strategy) = slots::strategy_for_id(id) else {
                continue;
            };
            if let Some(decorator) = decorator_override {
                strategy.decorator = decorator;
            }
            let mut grid = def.grid();
            let group_index = groups.len();
            let one_item = grid.capacity_mode() == slots::Capacity::OneItem;
            let mut one_item_taken = false;

            let mut items = Vec::new();
            let mut overflow = Vec::new();
            let ordered: Vec<(usize, &Carried)> = match strategy.group {
                Some(group) => order_for_grid(inventory.iter_group(group).collect()),
                // Пол и прилавок — вообще не группы `Inventory`: `ground` приходит уже в своём
                // порядке, а четыре прохода `sub_5B2190` названы именно для ЧЕЛОВЕЧЕСКОЙ группы
                // (док модуля).
                None => ground.iter().enumerate().collect(),
            };
            // Проход 1 — `sub_486600`: запомненная ячейка занимается ДО раздачи мест first-fit'ом
            // остальным; иначе сосед без памяти отнял бы её первым.
            let mut recalled: Vec<(usize, Placed)> = Vec::new();
            if !one_item && !memory.is_empty() {
                for &(source_index, item) in &ordered {
                    let Some(cell) = memory.cell(group_index, source_index) else {
                        continue;
                    };
                    let Some(footprint) = slots::footprint(item, tables) else {
                        continue;
                    };
                    if !grid.fits(cell.x, cell.y, footprint.0, footprint.1) {
                        continue;
                    }
                    grid.fill_rect(
                        CellRect {
                            x0: cell.x,
                            y0: cell.y,
                            x1: cell.x + footprint.0,
                            y1: cell.y + footprint.1,
                        },
                        slots::CELL_TAKEN,
                    );
                    recalled.push((source_index, cell));
                }
            }
            for (source_index, item) in ordered {
                let Some(footprint) = slots::footprint(item, tables) else {
                    overflow.push(source_index);
                    continue;
                };
                if one_item && one_item_taken {
                    overflow.push(source_index);
                    continue;
                }
                let remembered = recalled
                    .iter()
                    .find(|(index, _)| *index == source_index)
                    .map(|&(_, cell)| cell);
                // Проход 2 — прежний first-fit для всех, кого память не назвала.
                let landed = match remembered {
                    Some(cell) => Some(cell),
                    None => grid.place(footprint.0, footprint.1),
                };
                match landed {
                    Some(cell) => {
                        one_item_taken = true;
                        // sub_485260 (ветка `+44 == 1`): в one_item-слоте бокс предмета
                        // ЦЕНТРИРУЕТСЯ в прямоугольнике группы — SetPos((W − 10·cells_w)/2, (H −
                        // 10·cells_h)/2), а не в углу (иначе пистолет 5×3 в «руках» 16×4 уезжал на
                        // 55 px влево); Normal/Unlimited остаются на плоской формуле `item_rect`.
                        let rect = if one_item {
                            one_item_rect(def.region(), footprint)
                        } else {
                            let [origin_x, origin_y, ..] = grid.region();
                            item_rect((origin_x, origin_y), cell, footprint)
                        };
                        let icon =
                            icon_path(item, tables).unwrap_or_else(|| WRONG_IMAGE.to_owned());
                        items.push(SlotItem {
                            group: group_index,
                            inventory_slot: source_index,
                            cell,
                            footprint,
                            rect,
                            icon,
                            count: count_label(item),
                        });
                    }
                    None => overflow.push(source_index),
                }
            }
            groups.push(SlotGroupView {
                def: def.clone(),
                strategy,
                grid,
                items,
                overflow,
                scroll: 0,
            });
        }
        SlotLayout { groups }
    }

    /// Прокрутить полку земли (группы [`slots::StrategyKind::Ground`]) на `offset` клеток по X и
    /// вернуть применённое значение. ≙ `sub_485F60` ({ДИЗ}): `x = min(0, x)`, затем `x = max(x,
    /// ширина_видимая − ширина_сетки)` — сетка, выросшая вправо (`to_right`), листается до своего
    /// правого края и не дальше; предмет ставится в `10·(смещение + клетка)`. Рисование обрезает
    /// предметы рамкой полки (`sub_485260` включает Clipper только у неограниченной сетки).
    /// ⚠️ Оригинал хранит смещение в объекте слота и зажимает его только при прокрутке; порт
    /// пересобирает раскладку каждый кадр и зажимает при каждой сборке — полка, ставшая короче,
    /// не показывает пустоту справа.
    pub fn scroll_ground(&mut self, offset: i32) -> i32 {
        let mut applied = 0;
        for group in &mut self.groups {
            if group.strategy.kind != slots::StrategyKind::Ground
                || group.grid.capacity_mode() != slots::Capacity::Unlimited
            {
                continue;
            }
            let lowest = (group.def.width - group.grid.width()).min(0);
            let scroll = offset.min(0).max(lowest);
            let shift = slots::CELL_PIXELS * scroll;
            for item in &mut group.items {
                item.rect[0] += shift;
                item.rect[2] += shift;
            }
            group.scroll = scroll;
            applied = scroll;
        }
        applied
    }

    /// Над чем стоит пиксель `(x, y)` (авторские пиксели, пространство [`SlotDef::region`]):
    /// предмет, открытая или `always_busy` ячейка либо ничего. Группы пробуются ПОСЛЕДНЯЯ
    /// НАРИСОВАННАЯ ПЕРВОЙ ([`Self::groups`] в порядке рисования;
    /// [`crate::logic::interface::Screen::hit_test`] обходит детей с хвоста: хвост виден поверх
    /// раннего). Внутри группы: [`SlotDef::region`] (промах — следующая), затем
    /// [`Grid::pixel_to_cell`] (знаковое, усечение к нулю) и [`Grid::cell_is_open`] — чтобы
    /// ответить, `always_busy` ли свободная ячейка.
    #[must_use]
    pub fn hit(&self, x: i32, y: i32) -> Option<SlotHit> {
        for (group_index, group) in self.groups.iter().enumerate().rev() {
            let [left, top, right, bottom] = group.def.region();
            if x < left || x >= right || y < top || y >= bottom {
                continue;
            }
            let (cell_x, cell_y) = Grid::pixel_to_cell(x, y, left, top, (0, 0));
            // Прокрученная полка: на экране клетка `смещение + x` ({ДИЗ `sub_485F60`}), назад —
            // вычесть смещение (`sub_485680`).
            let cell_x = cell_x - group.scroll;
            // Хвост sub_485260: у one_item-слота вид предмета ЦЕНТРИРОВАН, логическая клетка —
            // (0,0); клик по видимой иконке обязан попасть в предмет, поэтому one_item-предмет
            // накрывает ВЕСЬ регион слота. Для Normal/Unlimited проверка по rect эквивалентна
            // клеточной.
            let item_hit = group.items.iter().position(|item| {
                if group.grid.capacity_mode() == slots::Capacity::OneItem {
                    return true;
                }
                cell_x >= item.cell.x
                    && cell_x < item.cell.x + item.footprint.0
                    && cell_y >= item.cell.y
                    && cell_y < item.cell.y + item.footprint.1
            });
            return Some(match item_hit {
                Some(item) => SlotHit::Item {
                    group: group_index,
                    item,
                },
                None => SlotHit::Cell {
                    group: group_index,
                    cell: (cell_x, cell_y),
                    open: group.grid.cell_is_open(cell_x, cell_y),
                },
            });
        }
        None
    }
}

/// `sub_5B2190`: порядок, в котором предметы человеческой группы хранения предлагаются
/// [`Grid::place`] — огнестрел, гранаты, представитель порта `Handheld` (вместо
/// недизассемблированного `32`, док модуля), затем остальное. [`slice::sort_by_key`] СТАБИЛЕН,
/// внутри корзины порядок слотов сохраняется — это всё дизассемблированное; СКАН внутри корзины —
/// реконструкция [`crate::logic::slots::Grid::place`]. Порядок важен: два предмета на ОДНУ ячейку —
/// предложенный первым её выигрывает, другой ложится куда есть место (или в overflow).
#[must_use]
fn order_for_grid(mut items: Vec<(usize, &Carried)>) -> Vec<(usize, &Carried)> {
    items.sort_by_key(|(_, item)| kind_bucket(slots::kind_of(item).bits()));
    items
}

/// Корзина, по которой сортирует [`order_for_grid`]: `0` первым, `3` последним.
pub(crate) fn kind_bucket(kind_bits: i32) -> u8 {
    match kind_bits {
        slots::kind::FIREARM => 0,
        slots::kind::GRENADE => 1,
        slots::kind::HANDHELD => 2,
        _ => 3,
    }
}

/// `(x + 10*cx, y + 10*cy, x + 10*(cx+w), y + 10*(cy+h))` — пиксельный прямоугольник одного
/// размещённого предмета от пиксельного начала его группы (`origin` = `x, y` [`Grid::region`], та
/// же пара, с которой начинается [`SlotDef::region`]) и его следа в клетках.
#[must_use]
pub fn item_rect(origin: (i32, i32), cell: Placed, footprint: (i32, i32)) -> [i32; 4] {
    let (origin_x, origin_y) = origin;
    let (width, height) = footprint;
    [
        origin_x + slots::CELL_PIXELS * cell.x,
        origin_y + slots::CELL_PIXELS * cell.y,
        origin_x + slots::CELL_PIXELS * (cell.x + width),
        origin_y + slots::CELL_PIXELS * (cell.y + height),
    ]
}

/// ≙ `sub_485260`, ветка one_item (`+44 == 1`): бокс предмета центрируется в прямоугольнике СЛОТА —
/// `SetPos((groupW − 10·w)/2, (groupH − 10·h)/2)` (усечение к нулю, как `idiv`). Возвращает готовый
/// экранный прямоугольник от региона группы.
pub fn one_item_rect(group_region: [i32; 4], footprint: (i32, i32)) -> [i32; 4] {
    let [left, top, right, bottom] = group_region;
    let (width, height) = footprint;
    let item_w = slots::CELL_PIXELS * width;
    let item_h = slots::CELL_PIXELS * height;
    [
        left + (right - left - item_w) / 2,
        top + (bottom - top - item_h) / 2,
        left + (right - left + item_w) / 2,
        top + (bottom - top + item_h) / 2,
    ]
}

/// Логический путь иконки носимого предмета — `"pictures/interface/inventory/" + item_shader +
/// ".tga"`. **Прежний док [`crate::level::hud`] называл не тот столбец**: `+64` (поле, которое
/// `sub_466B30` читает для иконки оружия в руках) считалось `item_model` по одному примеру
/// (`amc4`), где `item_model` случайно разрешается, а `item_shader` нет. По всему корпусу оверлея
/// КДР: из 182 предметов `item_shader` разрешается у 181, `item_model` — у 45 (полные числа —
/// [`crate::level::hud`], корпусный тест `crates/kdgame/tests/logic_slot_view.rs`). Диспетчеризация
/// по записи, которую предмет называет, — в том же порядке, что [`crate::logic::slots::footprint`]
/// (СОБСТВЕННАЯ запись оружия важнее вложенного патрона): они обязаны согласоваться. `None`, когда
/// предмет не называет записи или `item_shader` пуст; вызывающий рисует [`WRONG_IMAGE`].
///
/// Цифра-подпись количества на иконке ≙ `sub_52C1F0` (`0x52C1F0`). {ДИЗ} Вид предмета
/// (`SEItemView::ctor sub_4834C0`) создаёт ДОЧЕРНИЙ `Text`-виджет `"text"` (`SEItemView+0x70`):
/// шрифт `"oskar"`, цвет `56576`, прямоугольник — нижние 20 пикселей иконки, `align = 3` =
/// `BOTTOM|RIGHT`. Текст ставит `DragDropManager` слотом 5 (`sub_5B2E70` -> `sub_4863E0` ->
/// `Text::vt[41]`) — строку из `sub_52C1F0(буфер, thing)`: `ostringstream`, `switch
/// (sub_4FB390(info))` по классу `Info+0x14`, печать `<< [thing+0x18]`:
/// * `2` (ammo) — счёт обоймы БЕЗУСЛОВНО (пустая — `"0"`);
/// * `32` (medikit) — заряд, `64` (money) — сумма, безусловно;
/// * `1` (weapon) — ЕДИНСТВЕННЫЙ условный: только если `thing+0x18 != 0` (обойма надета) И
///   `[обойма+0x18] != 0`; цифра — второй счёт (у порта `Weapon::ammo` и `Weapon::rounds`);
/// * прочие — default: строка ПУСТА.
///
/// У оригинала слот 5 пересчитывает строку при создании вида и после каждой смены содержимого; порт
/// строит [`SlotLayout`] каждый кадр, так что подпись считается здесь, из того же [`Carried`].
#[must_use]
pub fn count_label(item: &Carried) -> String {
    match item {
        Carried::Weapon { ammo, rounds, .. } if ammo.is_some() && rounds.is_some_and(|n| n > 0) => {
            rounds.unwrap_or_default().to_string()
        }
        Carried::Ammo { count, .. } | Carried::Medikit { charge: count, .. } => {
            count.unwrap_or_default().to_string()
        }
        Carried::Money(amount) => amount.unwrap_or_default().to_string(),
        _ => String::new(),
    }
}

#[must_use]
pub fn icon_path(item: &Carried, tables: &ItemTables) -> Option<String> {
    // У денег в ресурсах КДР своя иконка `Pictures/Interface/Inventory/equipment/money.tga` {ДАН}
    // (рядом `moneycase.tga`); строки `equipment/` в `kdgame.exe` нет, стем приходит из ThingInfo,
    // построение которого для денег не прочитано, поэтому стем поставлен прямо на файл ресурса.
    // Промах закрывает [`WRONG_IMAGE`] — ветка «картинки нет», как у `sub_4834C0` [аннотация
    // 0x4834C0].
    if matches!(item, Carried::Money(_)) {
        return Some("pictures/interface/inventory/equipment/money.tga".to_owned());
    }
    // Стем иконки ключа — колонка `item_shader` ЕГО строки `equipment.txt`, не имя ключа. У
    // оригинала путь вида строится из строки записи ThingInfo (`SEItemView`, [аннотация 0x4834C0]:
    // то, что вернул `sub_537FC0` = запись+0x40 {ДИЗ 0x537FC0: `return this + 64`}, заполненную
    // `sub_544730` — строки "equipment." / "EquipmentInfoReader: " в нём же). {ВЫВ} колонка на
    // записи+0x40 — `item_shader`, единственная иконная строка таблицы; стемы ключей вида
    // `equipment/<файл>`, где `<файл>.tga` есть в ресурсах. {ДАН} ключи делят иконки:
    // `activity_key_1`/`activity_key_2` -> `equipment/crystall_key_1`,
    // `gann_key`/`troy_key`/`cybercenter_pass` -> `equipment/keylock`; имя и стем совпадают лишь
    // иногда (`picklock`). Имя без строки и пустой стем — `None` ([`WRONG_IMAGE`]), как у табличных
    // предметов ниже.
    if let Carried::Key(name) = item {
        let row = tables.equipment.get(name.as_str())?;
        let stem = row.common.item_shader.trim();
        return (!stem.is_empty()).then(|| format!("pictures/interface/inventory/{stem}.tga"));
    }
    let common = match (
        item.weapon(tables),
        item.ammo(tables),
        item.armor(tables),
        item.grenade(tables),
        item.equipment(tables),
    ) {
        (Some(weapon), ..) => &weapon.common,
        (_, Some(ammo), ..) => &ammo.common,
        (_, _, Some(armor), ..) => &armor.common,
        (_, _, _, Some(grenade), _) => &grenade.common,
        (_, _, _, _, Some(equipment)) => &equipment.common,
        _ => return None,
    };
    let stem = common.item_shader.trim();
    if stem.is_empty() {
        return None;
    }
    Some(format!("pictures/interface/inventory/{stem}.tga"))
}

/// Какой из ЧЕТЫРЁХ готовых растров иконки показан. У объекта вида четыре текстуры, построенные
/// ОДИН раз при создании (`0x484A70`/`0x484B50`/`0x484C30` — синтез,
/// [`crate::level::ui::tint_icon_variant`]); «подсветка» — смена ИНДЕКСА `[view+0x5C + 4*idx]`, а
/// не тонирование в кадре ({ДИЗ} `0x48638F`: `push [ecx + eax*4 + 0x5C]`). Индексы — значения,
/// которые `sub_486360` кладёт в `[+0x6C]`; имена — суффиксы файлов, которые оригинал ищет ПЕРЕД
/// синтезом. ⛔ В ресурсах КДР файлов `*_hl*`/`*_grayed*`/`*_norank*` нет, поэтому всегда работает
/// синтез.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconVariant {
    /// `0` — базовая картинка, как лежит в `Pictures/Interface/Inventory/`.
    #[default]
    Base,
    /// `1`, суффикс `_hl` — ЖЁЛТЫЙ (`push 0xffff`, `0x484BED`): пара «патрон + ствол».
    Highlight,
    /// `2`, суффикс `_grayed` — КРАСНЫЙ (`push 0xff`, `0x484B0D`): бойцу не хватает силы или интеллекта.
    /// Перебивает [`IconVariant::Highlight`].
    Grayed,
    /// `3`, суффикс `_norank` — БЕЛЫЙ (`push 0xffffff`, `0x484CCE`). ⛔ **В инвентаре НЕДОСТИЖИМ**:
    /// `sub_486360` выбирает индекс двумя `cmovne` по битам `0x02` и `0x04`, третьего нет — золотая
    /// таблица `icon_variant_index.tsv`: ответ в `0..=2` при любом из 20 наборов флагов. Вариант
    /// относится к товару в магазине (`CommodityItem`, `+0x54`), кто его пишет — **UNRESOLVED**.
    /// Порт СИНТЕЗИРУЕТ его (растр — часть доказанного алгоритма), но [`icon_variant`] его не
    /// выбирает.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    NoRank,
}

impl IconVariant {
    /// Номер слота в четвёрке текстур — то, что `sub_486360` пишет в `[+0x6C]`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub const fn index(self) -> usize {
        match self {
            IconVariant::Base => 0,
            IconVariant::Highlight => 1,
            IconVariant::Grayed => 2,
            IconVariant::NoRank => 3,
        }
    }

    /// Суффикс имени файла, который оригинал ищет перед синтезом; `None` у базовой картинки.
    #[must_use]
    pub const fn suffix(self) -> Option<&'static str> {
        Some(match self {
            IconVariant::Base => return None,
            IconVariant::Highlight => "_hl",
            IconVariant::Grayed => "_grayed",
            IconVariant::NoRank => "_norank",
        })
    }

    /// Цвет заливки, которым синтез красит половину растра — RGB, развёрнутый из `COLORREF`; `None`
    /// у базовой картинки (её не красят).
    #[must_use]
    pub const fn fill(self) -> Option<[u8; 3]> {
        Some(match self {
            IconVariant::Base => return None,
            // push 0x00FFFF -> COLORREF 0x00BBGGRR -> (R, G, B) = (255, 255, 0)
            IconVariant::Highlight => [255, 255, 0],
            // push 0x0000FF
            IconVariant::Grayed => [255, 0, 0],
            // push 0xFFFFFF
            IconVariant::NoRank => [255, 255, 255],
        })
    }
}

/// Логическое имя растра варианта — базовое имя с суффиксом ПЕРЕД расширением (`weapons/amcmk4.tga`
/// → `weapons/amcmk4_hl.tga`), как называются файлы, которые оригинал ищет до синтеза.
/// [`IconVariant::Base`] возвращает имя без изменений; имя без точки получает суффикс в конец.
#[must_use]
pub fn variant_path(base: &str, variant: IconVariant) -> String {
    let Some(suffix) = variant.suffix() else {
        return base.to_owned();
    };
    match base.rfind('.') {
        Some(dot) => format!("{}{suffix}{}", &base[..dot], &base[dot..]),
        None => format!("{base}{suffix}"),
    }
}

/// `sub_52CC90` + `sub_52CC20` вместе — хватает ли бойцу силы И интеллекта на предмет.
/// Оба предиката сняты золотой таблицей (`slots_requirements.tsv`) и живут в
/// [`slots::meets_wisdom`]/[`slots::meets_strength`]; здесь их конъюнкция, потому что `sub_486360`
/// получает ОДИН бит «требования не выполнены» и не различает, какое из двух.
#[must_use]
pub fn requirements_met(taker: &Taker, item: &ItemFacts) -> bool {
    slots::meets_wisdom(taker.wisdom, item.kind, item.wisdom)
        && slots::meets_strength(taker.strength, item.kind, item.strength)
}

/// Тип и калибр предмета так, как прочитал бы `sub_52D030`: `[info+0x14]` и `f80`/`f94`.
/// В порте калибр — столбец `caliber` строки `weapons.txt`/`ammunition.txt`
/// ([`crate::logic::items::WeaponInfo::caliber`], [`crate::logic::items::AmmoInfo::caliber`]);
/// у остального калибра нет, и `f32::NAN` — не «неизвестно», а значение, НЕ РАВНОЕ ничему, как
/// ведёт себя `ucomiss` оригинала.
#[must_use]
fn kind_and_caliber(item: &Carried, tables: &ItemTables) -> (i32, f32) {
    let kind = slots::kind_of(item).bits();
    let caliber = match item {
        Carried::Weapon { .. } => item.weapon(tables).map(|weapon| weapon.caliber),
        Carried::Ammo { .. } => item.ammo(tables).map(|ammo| ammo.caliber),
        _ => None,
    };
    (kind, caliber.unwrap_or(f32::NAN))
}

/// `sub_52D030` (`0x52D030`) над предметами порта — «эти двое — совместимая пара патрон/ствол».
/// Предикат СИММЕТРИЧЕН (вторая половина — `sub_528780`, байт в байт первая с переставленными
/// аргументами), сравнение калибров ТОЧНОЕ, без эпсилона:
/// `ucomiss` + `lahf` + `test ah,0x44` + `jnp`. Вся арифметика в [`slots::ammo_fits_weapon`]; здесь
/// только чтение таблиц.
#[must_use]
pub fn ammo_fits(a: &Carried, b: &Carried, tables: &ItemTables) -> bool {
    let (a_kind, a_caliber) = kind_and_caliber(a, tables);
    let (b_kind, b_caliber) = kind_and_caliber(b, tables);
    slots::ammo_fits_weapon(a_kind, a_caliber, b_kind, b_caliber)
}

/// `sub_486360` (`0x486360`) — какой из четырёх растров показать для `item`. ПОРЯДОК обязателен и
/// доказан исполнением байтов (`crates/kdgame/oracle/gold/icon_variant_index.tsv`): индекс
/// обнуляется, `cmovne` по биту `0x02` ставит `1`, `cmovne` по биту `0x04` — `2`; второй ПОСЛЕ
/// первого, поэтому **`_grayed` перебивает `_hl`**.
/// * `taker` — боец, которому предмет принадлежит; `None` у раскладки товара на прилавке —
///   требования не проверяются (бит `0x04` никто не выставит).
/// * `interest` — предмет-«интерес»: тот, что игрок держит на курсоре, либо над которым курсор
///   провисел дольше [`HIGHLIGHT_HOVER_SECONDS`] ([`IconInterest`]).
#[must_use]
pub fn icon_variant(
    taker: Option<&Taker>,
    item: &Carried,
    interest: Option<&Carried>,
    tables: &ItemTables,
) -> IconVariant {
    if let (Some(taker), Some(facts)) = (taker, slots::facts_for(item, tables)) {
        if !requirements_met(taker, &facts) {
            return IconVariant::Grayed;
        }
    }
    if let Some(interest) = interest {
        if ammo_fits(item, interest, tables) {
            return IconVariant::Highlight;
        }
    }
    IconVariant::Base
}

/// Сколько курсор обязан провисеть над предметом, чтобы тот стал «интересом» и зажёг совместимые
/// иконки — `2.0` секунды.
/// {ДИЗ} `comiss` с `[0x682300]`, четыре байта по адресу — `0x40000000` = `2.0f`. Сравнение СТРОГОЕ
/// (`ja`): ровно две секунды ещё не считаются.
pub const HIGHLIGHT_HOVER_SECONDS: f32 = 2.0;

/// «Над чем висит курсор и как давно» — вход подсветки, которая пересчитывается СОБЫТИЯМИ, а не
/// каждым кадром. Событий три, все у оригинала: курсор провисел над предметом дольше
/// [`HIGHLIGHT_HOVER_SECONDS`]; курсор ушёл с предмета; предмет подняли на курсор (тогда он
/// «интерес» всё время перетаскивания, таймера нет). ⚠️ Тип держит НЕ предмет, а его адрес в
/// раскладке (`(группа, номер)`), как [`CellMemory`]: раскладка пересобирается каждый кадр, а копия
/// [`Carried`] пережила бы продажу предмета.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IconInterest {
    hovered: Option<(usize, usize)>,
    /// Момент, когда курсор встал на [`Self::hovered`]; значим, пока тот `Some`.
    since_seconds: f32,
}

impl IconInterest {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Кадровое обновление: `hit` — предмет под курсором сейчас (`None` — курсор не над предметом),
    /// `now` — часы сцены.
    /// Возвращает предмет-«интерес» ИЛИ `None`. Смена предмета под курсором перезапускает таймер;
    /// уход курсора гасит интерес немедленно.
    pub fn update(&mut self, now: f32, hit: Option<(usize, usize)>) -> Option<(usize, usize)> {
        if self.hovered != hit {
            self.hovered = hit;
            self.since_seconds = now;
        }
        let hovered = self.hovered?;
        (now - self.since_seconds > HIGHLIGHT_HOVER_SECONDS).then_some(hovered)
    }

    /// Забыть всё — экран закрылся, раскладка перестроилась под другого бойца.
    pub fn clear(&mut self) {
        self.hovered = None;
        self.since_seconds = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{AmmoInfo, DamageType, ItemCommon, WeaponInfo};

    /// Корпусные/живые случаи — в `tests/logic_slot_view.rs` (нужен `ItemTables::load`); здесь то,
    /// что [`icon_path`] отвечает совсем без таблицы.
    #[test]
    fn icon_path_is_none_for_an_item_no_table_names() {
        let tables = ItemTables::default();
        assert_eq!(icon_path(&Carried::Key("pass".to_owned()), &tables), None);
        assert_eq!(
            icon_path(
                &Carried::Weapon {
                    weapon: "нет такого".to_owned(),
                    ammo: None,
                    rounds: None
                },
                &tables
            ),
            None
        );
    }

    /// У денег в ресурсах КДР собственная иконка — полка окна банкомата рисует её, а не теряет предмет.
    #[test]
    fn money_icons_from_the_shipped_equipment_picture() {
        let tables = ItemTables::default();
        assert_eq!(
            icon_path(&Carried::Money(Some(1000)), &tables),
            Some("pictures/interface/inventory/equipment/money.tga".to_owned()),
        );
    }

    /// Стем иконки ключа — колонка `item_shader` ЕГО строки `equipment.txt`.
    /// {ДАН} ключи делят иконки: `activity_key_1`/`activity_key_2` несут
    /// `equipment/crystall_key_1`, `gann_key`/`troy_key`/`cybercenter_pass` — `equipment/keylock`;
    /// имя ключа и стем совпадают только иногда (`picklock`). Имя без строки — `None`, пустой стем
    /// — `None`.
    #[test]
    fn key_icon_is_the_shader_of_its_own_equipment_row() {
        use crate::logic::items::EquipmentInfo;

        let mut tables = ItemTables::default();
        let mut picklock = EquipmentInfo::default();
        picklock.common.sys_name = "picklock".to_owned();
        picklock.common.item_shader = "equipment/picklock".to_owned();
        tables.equipment.insert("picklock".to_owned(), picklock);
        let mut gann = EquipmentInfo::default();
        gann.common.sys_name = "gann_key".to_owned();
        gann.common.item_shader = "equipment/keylock".to_owned();
        tables.equipment.insert("gann_key".to_owned(), gann);
        let mut bare = EquipmentInfo::default();
        bare.common.sys_name = "bare".to_owned();
        tables.equipment.insert("bare".to_owned(), bare);

        assert_eq!(
            icon_path(&Carried::Key("picklock".to_owned()), &tables),
            Some("pictures/interface/inventory/equipment/picklock.tga".to_owned()),
        );
        assert_eq!(
            icon_path(&Carried::Key("gann_key".to_owned()), &tables),
            Some("pictures/interface/inventory/equipment/keylock.tga".to_owned()),
            "иконка берётся из item_shader строки, а не из имени ключа"
        );
        assert_eq!(
            icon_path(&Carried::Key("нет такого".to_owned()), &tables),
            None,
            "имени без строки таблицы иконки нет -- рисуется wrong_image"
        );
        assert_eq!(
            icon_path(&Carried::Key("bare".to_owned()), &tables),
            None,
            "пустой item_shader -- None, а не путь с пустым стемом"
        );
    }

    /// Пустая ячейка `item_shader` — `None`, а не путь из пустой строки: от различия зависит
    /// запасной [`WRONG_IMAGE`] вызывающего.
    #[test]
    fn icon_path_is_none_for_an_empty_shader_cell() {
        let mut tables = ItemTables::default();
        tables.weapons.insert(
            "bare".to_owned(),
            WeaponInfo {
                common: ItemCommon {
                    sys_name: "bare".to_owned(),
                    item_shader: String::new(),
                    ..ItemCommon::default()
                },
                ..WeaponInfo::default()
            },
        );
        let item = Carried::Weapon {
            weapon: "bare".to_owned(),
            ammo: None,
            rounds: None,
        };
        assert_eq!(icon_path(&item, &tables), None);
    }

    /// Формула целиком: `item_shader` становится всем путём, префикс и `.tga` включены.
    #[test]
    fn icon_path_joins_the_prefix_the_shader_stem_and_the_extension() {
        let mut tables = ItemTables::default();
        tables.weapons.insert(
            "amc4".to_owned(),
            WeaponInfo {
                common: ItemCommon {
                    sys_name: "amc4".to_owned(),
                    item_shader: "weapons/amcmk4".to_owned(),
                    ..ItemCommon::default()
                },
                ..WeaponInfo::default()
            },
        );
        let item = Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: None,
            rounds: None,
        };
        assert_eq!(
            icon_path(&item, &tables),
            Some("pictures/interface/inventory/weapons/amcmk4.tga".to_owned())
        );
    }

    /// [`item_rect`] сам по себе — те же числа, что
    /// `item_rect_matches_the_authored_formula_exactly` в `tests/logic_slot_view.rs` проверяет
    /// через публичный реэкспорт; продублировано, чтобы `cargo test -p kdgame --lib slot_view` не
    /// был пустым гейтом.
    #[test]
    fn item_rect_is_the_authored_formula() {
        assert_eq!(
            item_rect((420, 309), Placed { x: 2, y: 1 }, (4, 3)),
            [440, 319, 480, 349]
        );
    }

    /// Контракт [`CellMemory`]: запись, чтение, гашение, `Fill`.
    /// Точные значения, обе стороны каждой границы (есть запись / нет) и отвергнутая гипотеза
    /// `assert_ne!`: ключ — ПАРА, а не слот.
    #[test]
    fn cell_memory_remembers_forgets_and_clears_by_the_group_slot_pair() {
        let mut memory = CellMemory::new();
        assert!(memory.is_empty());
        assert_eq!(memory.cell(0, 3), None);

        memory.remember(0, 3, Placed { x: 4, y: 2 });
        assert!(!memory.is_empty());
        assert_eq!(memory.cell(0, 3), Some(Placed { x: 4, y: 2 }));
        assert_eq!(
            memory.cell(1, 3),
            None,
            "тот же слот в другой группе -- другая запись"
        );
        assert_eq!(
            memory.cell(0, 4),
            None,
            "соседний слот той же группы -- тоже"
        );

        // Перезапись, а не вторая запись рядом.
        memory.remember(0, 3, Placed { x: 0, y: 0 });
        assert_eq!(memory.cell(0, 3), Some(Placed { x: 0, y: 0 }));
        assert_ne!(
            memory.cell(0, 3),
            Some(Placed { x: 4, y: 2 }),
            "отвергнутая гипотеза: `remember` копит записи, а не заменяет"
        );

        memory.forget(0, 3);
        assert_eq!(memory.cell(0, 3), None);
        assert!(memory.is_empty());

        memory.remember(2, 9, Placed { x: 1, y: 1 });
        memory.remember(3, 9, Placed { x: 2, y: 2 });
        memory.clear();
        assert!(memory.is_empty());
        assert_eq!(memory.cell(2, 9), None);
        assert_eq!(memory.cell(3, 9), None);
    }

    /// Два ствола и два патрона к ним, чтобы проверять [`icon_variant`] на настоящей паре калибров,
    /// а не на выдуманной.
    fn caliber_tables() -> ItemTables {
        let mut tables = ItemTables::default();
        for (name, caliber, wisdom, strength) in [("du", 0.4, 10, 20), ("heavy", 0.7, 10, 90)] {
            tables.weapons.insert(
                name.to_owned(),
                WeaponInfo {
                    common: ItemCommon {
                        sys_name: name.to_owned(),
                        item_shader: format!("weapons/{name}"),
                        ..ItemCommon::default()
                    },
                    caliber,
                    wisdom,
                    strength,
                    ..WeaponInfo::default()
                },
            );
        }
        for (name, caliber) in [("du_shell", 0.4), ("heavy_shell", 0.7)] {
            tables.ammunition.insert(
                name.to_owned(),
                AmmoInfo {
                    common: ItemCommon {
                        sys_name: name.to_owned(),
                        item_shader: format!("ammo/{name}"),
                        ..ItemCommon::default()
                    },
                    caliber,
                    shells_effect: String::new(),
                    basic_damage: 0,
                    additional_damage: 0,
                    basic_damage_type: DamageType::default(),
                    additional_damage_type: DamageType::default(),
                    range: 0,
                    falloff_level: 0,
                    damage_falloff: 0,
                    basic_quality: 30,
                    damage_radius: 0.0,
                    trace_effect: String::new(),
                    hit_effect: String::new(),
                },
            );
        }
        tables
    }

    fn weapon(name: &str) -> Carried {
        Carried::Weapon {
            weapon: name.to_owned(),
            ammo: None,
            rounds: None,
        }
    }

    fn shell(name: &str) -> Carried {
        Carried::Ammo {
            ammo: name.to_owned(),
            count: Some(10),
        }
    }

    fn strong_taker() -> Taker {
        Taker {
            move_points: 100,
            wisdom: 100,
            strength: 100,
            can_use_scuba: false,
            pick_up_mps_per_kg: crate::logic::unit_inv::UnitInvExtra::IMAGE.pick_up_mps_per_kg,
        }
    }

    /// [`ammo_fits`] симметричен, точен и знает только пару «патрон + ствол».
    #[test]
    fn ammo_fits_is_symmetric_exact_and_only_for_an_ammo_weapon_pair() {
        let tables = caliber_tables();
        assert!(ammo_fits(&weapon("du"), &shell("du_shell"), &tables));
        assert!(
            ammo_fits(&shell("du_shell"), &weapon("du"), &tables),
            "sub_528780 -- та же проверка с переставленными аргументами"
        );
        assert!(
            !ammo_fits(&weapon("du"), &shell("heavy_shell"), &tables),
            "0.4 != 0.7 -- сравнение ТОЧНОЕ, без эпсилона"
        );
        assert!(
            !ammo_fits(&weapon("du"), &weapon("du"), &tables),
            "два ствола -- не пара, как бы ни совпали калибры"
        );
        assert!(
            !ammo_fits(&shell("du_shell"), &shell("du_shell"), &tables),
            "две стопки патронов -- тоже"
        );
    }

    /// Порядок `sub_486360`: `_grayed` (бит `0x04`) перебивает `_hl` (бит `0x02`), а не наоборот;
    /// отвергнутая гипотеза проверена явно.
    #[test]
    fn icon_variant_lets_grayed_win_over_highlight() {
        let tables = caliber_tables();
        let gun = weapon("heavy");
        let interest = shell("heavy_shell");
        let weakling = Taker {
            strength: 10,
            ..strong_taker()
        };

        assert_eq!(
            icon_variant(Some(&strong_taker()), &gun, Some(&interest), &tables),
            IconVariant::Highlight
        );
        assert_eq!(
            icon_variant(Some(&weakling), &gun, Some(&interest), &tables),
            IconVariant::Grayed,
            "требования не выполнены -- _grayed, хотя патрон и подходит"
        );
        assert_ne!(
            icon_variant(Some(&weakling), &gun, Some(&interest), &tables),
            IconVariant::Highlight
        );
        assert_eq!(
            icon_variant(Some(&weakling), &gun, None, &tables),
            IconVariant::Grayed
        );
        assert_eq!(
            icon_variant(Some(&strong_taker()), &gun, None, &tables),
            IconVariant::Base,
            "интереса нет -- базовая картинка"
        );
        assert_eq!(
            icon_variant(None, &gun, Some(&interest), &tables),
            IconVariant::Highlight,
            "без бойца требования не проверяются вовсе"
        );
    }

    /// ⛔ `_norank` не выбирается ни при каких входах ([`IconVariant::NoRank`]).
    #[test]
    fn icon_variant_never_answers_norank() {
        let tables = caliber_tables();
        let items = [
            weapon("du"),
            weapon("heavy"),
            shell("du_shell"),
            shell("heavy_shell"),
            Carried::Key("pass".to_owned()),
        ];
        for taker in [None, Some(strong_taker())] {
            for item in &items {
                for interest in [None, Some(&items[0]), Some(&items[2])] {
                    assert_ne!(
                        icon_variant(taker.as_ref(), item, interest, &tables),
                        IconVariant::NoRank
                    );
                }
            }
        }
    }

    /// [`variant_path`]: суффикс встаёт ПЕРЕД расширением, база остаётся собой.
    #[test]
    fn variant_path_inserts_the_suffix_before_the_extension() {
        let base = "pictures/interface/inventory/weapons/amcmk4.tga";
        assert_eq!(variant_path(base, IconVariant::Base), base);
        assert_eq!(
            variant_path(base, IconVariant::Highlight),
            "pictures/interface/inventory/weapons/amcmk4_hl.tga"
        );
        assert_eq!(
            variant_path(base, IconVariant::Grayed),
            "pictures/interface/inventory/weapons/amcmk4_grayed.tga"
        );
        assert_eq!(
            variant_path(base, IconVariant::NoRank),
            "pictures/interface/inventory/weapons/amcmk4_norank.tga"
        );
        assert_eq!(
            variant_path("noextension", IconVariant::Highlight),
            "noextension_hl"
        );
    }

    /// [`IconInterest`]: две секунды СТРОГО, смена предмета перезапускает таймер, уход гасит.
    #[test]
    fn icon_interest_ripens_only_past_two_seconds_of_hover() {
        let mut interest = IconInterest::new();
        assert_eq!(interest.update(0.0, Some((0, 1))), None);
        assert_eq!(interest.update(1.9, Some((0, 1))), None);
        assert_eq!(
            interest.update(2.0, Some((0, 1))),
            None,
            "ровно 2.0 -- ещё не считается, сравнение строгое"
        );
        assert_eq!(interest.update(2.01, Some((0, 1))), Some((0, 1)));

        // Курсор переехал на соседний предмет — таймер с нуля.
        assert_eq!(interest.update(2.02, Some((0, 2))), None);
        assert_eq!(interest.update(4.03, Some((0, 2))), Some((0, 2)));

        // Ушёл с предметов вовсе.
        assert_eq!(interest.update(4.04, None), None);
        assert_eq!(interest.update(9.0, None), None);

        interest.update(9.0, Some((1, 0)));
        interest.clear();
        assert_eq!(interest.update(9.0, Some((1, 0))), None);
    }

    /// Порядок корзин [`order_for_grid`]: огнестрел, граната, `Handheld`, остальное — по
    /// [`kind_bucket`] стабильно сортирует, так что это весь контракт.
    #[test]
    fn kind_bucket_orders_firearm_before_grenade_before_handheld_before_the_rest() {
        assert!(kind_bucket(slots::kind::FIREARM) < kind_bucket(slots::kind::GRENADE));
        assert!(kind_bucket(slots::kind::GRENADE) < kind_bucket(slots::kind::HANDHELD));
        assert!(kind_bucket(slots::kind::HANDHELD) < kind_bucket(slots::kind::AMMO));
        assert!(kind_bucket(slots::kind::HANDHELD) < kind_bucket(slots::kind::ARMOR));
    }
}
