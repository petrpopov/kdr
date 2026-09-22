//! M8/B3-1: the SCREEN half of the slots engine — turning a [`SlotTable`] plus a body's live
//! [`Inventory<Carried>`] into pixel rectangles and icon paths an `interface_overlay` can draw,
//! and answering "what is under this pixel" for a click.
//!
//! [`super::slots`] is the engine (grid, capacity, the accept predicate) and is already proven by
//! golden tables — nothing here reimplements any of it. This module only calls it: [`SlotDef::grid`]
//! for the grid, [`Grid::place`] for where an item lands, [`Grid::pixel_to_cell`]/
//! [`Grid::cell_is_open`] for the click test.
//!
//! # Two things this module supplies that [`super::slots`] structurally cannot
//!
//! * **Which order items are OFFERED to [`Grid::place`]** when several of them share one group's
//!   grid — [`order_for_grid`], `sub_5B2190`. The engine itself places one item at a time and does
//!   not know about siblings.
//! * **The icon path** ([`icon_path`]) — a NEW column reading (`item_shader`, not `item_model`;
//!   see [`crate::level::hud`]'s corrected doc), not a slots-engine fact at all.
//!
//! # `sub_5B2190`'s four passes, and the one bit the port cannot honour literally
//!
//! The original lays a human storage group out in four passes over the SAME item list: first
//! every item of type `1` (firearm), then every `4` (grenade), then every `32`, then everything
//! else. Disassembled as a pass ORDER, not as a scan order inside one pass — see
//! [`order_for_grid`]'s own doc for why only the order matters here.
//!
//! `32` is one of the four bits [`super::slots::Kind::Handheld`] already collapses into `256`
//! (module doc of [`super::slots`]: "the four unknown bits are indistinguishable to every
//! predicate that reads them"). That collapse means this port's [`super::slots::kind_of`] can
//! never answer `32` for anything — so the THIRD pass here is keyed on
//! [`super::slots::kind::HANDHELD`] (`256`), the same representative the rest of the crate already
//! standardised on, rather than on a literal `32` no [`super::carried::Carried`] value can ever
//! produce. Consistent with the existing convention, not a new guess.

use super::carried::Carried;
use super::death::Inventory;
use super::items::ItemTables;
use super::slots::{
    self, CellRect, Decorator, Grid, ItemFacts, Placed, SlotDef, SlotTable, StrategyDef, Taker,
};
use std::collections::BTreeMap;

/// `Pictures/Interface/Inventory/wrong_image.tga`, 320×240 — shown for an item whose icon does not
/// resolve, per [`icon_path`]'s own doc.
pub const WRONG_IMAGE: &str = "pictures/interface/inventory/wrong_image.tga";

/// One item, already placed in its group's grid — the geometry an `interface_overlay` draws and a
/// click resolves against.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotItem {
    /// Which [`SlotLayout::groups`] entry this item belongs to — the position [`SlotLayout::build`]
    /// gave that row, which is the table row's own index whenever every bound row resolves (the
    /// production case: every entry of [`super::slots::INVENTORY_SLOT_BINDINGS`]/
    /// [`super::slots::TRADE_SLOT_BINDINGS`] names a row the shipped table actually has).
    pub group: usize,
    /// The index this item was READ from: a slot of [`Inventory<Carried>`] for a human storage
    /// group ([`StrategyDef::group`] is `Some`), or a position in the `ground` slice
    /// [`SlotLayout::build`] was given (`None` groups — the floor and the market counter, which
    /// this port's [`Inventory`] does not model at all).
    pub inventory_slot: usize,
    /// The cell its top-left corner landed on.
    pub cell: Placed,
    /// Width × height in CELLS — [`super::slots::footprint`].
    pub footprint: (i32, i32),
    /// `[left, top, right, bottom]` in the same authored pixels [`SlotDef::region`] is in.
    pub rect: [i32; 4],
    /// The logical picture path — [`icon_path`], or [`WRONG_IMAGE`] when that answers `None`.
    pub icon: String,
    /// ⭐ KDR-120: цифра-подпись количества на иконке — [`count_label`]'s answer, rebuilt with the
    /// layout every frame. Empty for every class the original's switch does not name.
    pub count: String,
}

/// One row of the slot table, laid out: its definition, its resolved strategy, the grid it filled,
/// what landed and what did not.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotGroupView {
    pub def: SlotDef,
    /// [`super::slots::strategy_for_id`]'s answer, with the binding's own decorator override
    /// applied on top when [`SlotLayout::build`] was given one — the screen re-decorates
    /// `S_HANDS` this way (`Decorator::Unloading`), and the factory's own choice is what every
    /// other row keeps (see [`super::slots::INVENTORY_SLOT_BINDINGS`]'s own doc).
    pub strategy: StrategyDef,
    /// The filled grid — [`SlotDef::grid`] plus every [`SlotItem`] this view holds.
    pub grid: Grid,
    pub items: Vec<SlotItem>,
    /// Indices ([`SlotItem::inventory_slot`]'s own namespace) that did not fit anywhere in this
    /// group's grid. The original hands these to the ground (`sub_53DD60`, via `sub_5B0650`);
    /// this port does not do that HERE — see the module's own M8/B3-1 doc — it only refuses to
    /// lose them silently.
    pub overflow: Vec<usize>,
}

/// A whole screen's worth of groups, in the order [`SlotLayout::build`] was given them — which is
/// draw order, and therefore [`SlotLayout::hit`]'s own hit-test order reversed.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotLayout {
    pub groups: Vec<SlotGroupView>,
}

/// What a screen pixel landed on.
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
/// модель предмета.
///
/// **Доказано дизассемблером** (`docs/audit/m8/recon-drop-tail.md`, [ДИЗ] `0x48436C–0x48437C`):
/// координата ячейки живёт в перетаскиваемом объекте вида по смещениям `+8`/`+0x0C`, а модель
/// предмета (`sub_520630`/`sub_516F50`/`sub_51F670`) знает только группу и номер слота — координаты
/// в ней нет вообще. Объект вида существует ровно столько, сколько открыт экран.
///
/// **Вывод порта** (не прочитан дизассемблером): раз координата живёт вне модели и умирает вместе с
/// экраном, ручное выравнивание переживает КАДР, но не переживает закрытие экрана. Отсюда весь
/// контракт этого типа: карта `(группа, слот) -> ячейка`, которую заполняет сброс
/// ([`crate::logic::slot_drag::drop_into`]) и обнуляет открытие экрана ([`Self::clear`]).
///
/// ⚠️ Ключ — ПАРА, а не слот: индекс группы берётся из той же раскладки
/// ([`SlotLayout::groups`]), для которой память и построена, и он стабилен, пока список привязок
/// не менялся ([`SlotItem::group`]'s own doc). Класть координату в [`super::carried::Carried`]
/// нельзя: у оригинала её там нет, и предмет, переложенный в другой контейнер, не должен таскать
/// за собой чужую ячейку.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CellMemory {
    cells: BTreeMap<(usize, usize), Placed>,
}

impl CellMemory {
    /// Пустая память — раскладка будет построена целиком first-fit'ом, как до этого блока.
    #[must_use]
    pub fn new() -> Self {
        Self {
            cells: BTreeMap::new(),
        }
    }

    /// Запомнить, что предмет из слота `slot` группы `group` лежит углом в `cell`.
    ///
    /// Зовётся ПОСЛЕ успешного сброса — `sub_484E00` (`0x484E00`) кладёт предмет ровно в заданную
    /// ячейку, и эта ячейка тут же становится тем, что помнит объект вида до конца сеанса экрана.
    pub fn remember(&mut self, group: usize, slot: usize, cell: Placed) {
        self.cells.insert((group, slot), cell);
    }

    /// Забыть ячейку — предмет ушёл со слота (взят на курсор, продан, выброшен).
    ///
    /// Без этого слот, освободившийся под другим предметом, унаследовал бы чужую координату:
    /// у оригинала объект вида в этот момент просто уничтожается (`sub_485130` вынимает предмет
    /// из группы немедленно, см. [`crate::logic::slot_drag::take`]).
    pub fn forget(&mut self, group: usize, slot: usize) {
        self.cells.remove(&(group, slot));
    }

    /// Что память знает про пару `(группа, слот)`; `None` — ничего, предмет пойдёт обычным
    /// first-fit'ом.
    #[must_use]
    pub fn cell(&self, group: usize, slot: usize) -> Option<Placed> {
        self.cells.get(&(group, slot)).copied()
    }

    /// `SlotStrategy::Fill` (`sub_5B2190`, `0x5B2190`): экран открыт заново — раскладка строится с
    /// нуля, всё, что игрок выравнивал руками, теряется.
    ///
    /// ⚠️ **Тело `sub_5B2190` дизассемблером НЕ прочитано.** Разведка доказала только ПОРЯДОК его
    /// четырёх проходов по типам (см. [`order_for_grid`]) и то, что он зовётся при открытии
    /// экрана. Порт воспроизводит КОНТРАКТ («открытие экрана раскладывает заново»), а не текст
    /// функции.
    pub fn clear(&mut self) {
        self.cells.clear();
    }

    /// Ничего не запомнено — [`SlotLayout::build_with_memory`] тогда в точности равен
    /// [`SlotLayout::build`].
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Копия памяти, в которой оставлены только группы с номером `>= offset`, и номера сдвинуты на
    /// `offset` вниз.
    ///
    /// ⛔ **Это ЧИСТО ПОРТОВАЯ сантехника, у оригинала соответствия нет и адреса тоже.**
    /// `TradeScreen` в этом порте собирает раскладку ДВУМЯ вызовами
    /// [`SlotLayout::build_with_memory`] (прилавок читает свой список товаров, карманы — живой
    /// [`Inventory`]), после чего склеивает группы в один [`SlotLayout`] и перенумеровывает их
    /// ([`crate::level::scene`]'s `trade_layout`). Память живёт в СКЛЕЕННОЙ нумерации, а второму
    /// вызову нужна его собственная — этот метод и есть перевод между ними.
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
    /// Lay out every bound group: `table.get(name)` for the geometry,
    /// [`super::slots::strategy_for_id`] for the storage it draws from, then
    /// [`Grid::place`] one item at a time in [`order_for_grid`]'s order.
    ///
    /// A binding whose name the table does not carry, or whose `id` no strategy answers, is
    /// skipped rather than made to panic — the production callers ([`super::slots::
    /// INVENTORY_SLOT_BINDINGS`]/[`super::slots::TRADE_SLOT_BINDINGS`] over the shipped table)
    /// never hit this, and `tests/logic_slots.rs` already gates that they never will.
    ///
    /// ⚠️ **[`Grid::place`]'s `Capacity::OneItem` branch does not mark a cell busy** — it only
    /// ever checks "is the grid still all-`CELL_FREE`", which is safe in production PURELY
    /// because every `one_item` row binds to a group whose own [`Inventory`] range is exactly one
    /// slot (`S_HANDS`/`S_BODY`/`S_HEAD` — a second item can never even reach [`Self::build`], it
    /// is refused earlier, at [`Inventory::insert`]). This loop does not rely on that structural
    /// guarantee holding forever: it refuses a SECOND item of a `OneItem` grid itself, to
    /// `overflow`, without a second call to [`Grid::place`] that the primitive would otherwise
    /// answer `Some` to again.
    #[must_use]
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
    /// `sub_486600` и кладёт предмет ровно туда, не сканируя группу вовсе.
    ///
    /// Два прохода по каждой группе, в этом порядке:
    ///
    /// 1. предметы, для которых `memory` знает ячейку **и** она свободна, **и** предмет туда
    ///    влезает ([`Grid::fits`]) — встают ровно туда, ячейки помечаются занятыми
    ///    ([`Grid::fill_rect`]); [`Grid::place`] для них не зовётся ни разу, ровно как `sub_486600`
    ///    не зовёт скан;
    /// 2. все остальные — прежним first-fit'ом ([`Grid::place`]) в прежнем порядке
    ///    [`order_for_grid`]. Предмет, чья запомненная ячейка занята или не влезла, попадает сюда;
    ///    память при этом НЕ чистится — её перезапишет следующий успешный сброс.
    ///
    /// Порядок самого списка [`SlotGroupView::items`] не меняется: он остаётся порядком
    /// [`order_for_grid`], потому что от него зависят индексы, которыми [`Self::hit`] отвечает
    /// вызывающему.
    ///
    /// ⚠️ [`slots::Capacity::OneItem`]-сетки память ИГНОРИРУЮТ: у них позиция всегда `(0, 0)`
    /// ([`Grid::place`]'s own branch), запоминать там нечего, а пометка ячейки занятой изменила бы
    /// поведение примитива, который её сознательно не ставит (см. предупреждение у [`Self::build`]).
    ///
    /// ⚠️ **Тело `sub_486600` дизассемблером НЕ прочитано.** Доказан вход в него
    /// ([ДИЗ] `0x484E00–0x484E42`: «если желаемая позиция != 0 → jmp `sub_486600`») и то, что
    /// сканирования по группе на этом пути нет. Порт воспроизводит КОНТРАКТ этой функции — «кладёт
    /// в заданную ячейку либо отказывает» — а не её текст.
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
                // The floor and the market counter are not `Inventory` groups at all -- `ground`
                // arrives already in its own order, and `sub_5B2190`'s four passes are named as a
                // pass over a HUMAN group specifically (module doc).
                None => ground.iter().enumerate().collect(),
            };
            // Проход 1 -- `sub_486600`: запомненная ячейка занимается ДО того, как first-fit
            // раздаст места остальным. Иначе сосед, у которого памяти нет, отнял бы её первым.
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
                // Проход 2 -- прежний first-fit для всех, кого память не назвала.
                let landed = match remembered {
                    Some(cell) => Some(cell),
                    None => grid.place(footprint.0, footprint.1),
                };
                match landed {
                    Some(cell) => {
                        one_item_taken = true;
                        // ⭐ sub_485260 (ветка `+44 == 1`): в one_item-слоте бокс предмета
                        // ЦЕНТРИРУЕТСЯ в прямоугольнике группы — SetPos((W − 10·cells_w)/2,
                        // (H − 10·cells_h)/2) — а не ставится в её угол. Пистолет 5×3 в
                        // «руках» 16×4 иначе уезжал на 55 px влево (живой баг владельца);
                        // Normal/Unlimited-группы остаются на плоской формуле `item_rect`.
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
            });
        }
        SlotLayout { groups }
    }

    /// What pixel `(x, y)` (authored pixels, [`SlotDef::region`]'s own space) is over: an item,
    /// an open or `always_busy` cell, or nothing.
    ///
    /// Groups are tried LAST DRAWN FIRST — [`Self::groups`] is draw order, and
    /// [`crate::logic::interface::Screen::hit_test`] walks its own children the same way, tail
    /// first, because the tail is what actually shows on top of an earlier group's rectangle.
    /// Within a group: the group's own [`SlotDef::region`] first (a miss moves on to the next
    /// group), then [`Grid::pixel_to_cell`] (signed, truncating toward zero — that division is
    /// never reimplemented here) and [`Grid::cell_is_open`] to answer whether the cell an item did
    /// not claim is `always_busy`.
    #[must_use]
    pub fn hit(&self, x: i32, y: i32) -> Option<SlotHit> {
        for (group_index, group) in self.groups.iter().enumerate().rev() {
            let [left, top, right, bottom] = group.def.region();
            if x < left || x >= right || y < top || y >= bottom {
                continue;
            }
            let (cell_x, cell_y) = Grid::pixel_to_cell(x, y, left, top, (0, 0));
            // ⭐ sub_485260-хвост: у one_item-слота вид предмета ЦЕНТРИРОВАН в группе, а
            // логическая клетка — (0,0); клик по видимой иконке обязан попадать в предмет,
            // поэтому one_item-предмет накрывает ВЕСЬ регион слота. Для Normal/Unlimited
            // проверка по rect эквивалентна клеточной (rect — те же клетки в пикселях).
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

/// `sub_5B2190`: the order a human storage group's items are offered to [`Grid::place`] — firearms
/// first, then grenades, then the port's own `Handheld` representative (see the module doc for why
/// that stands in for the undisassembled `32`), then everything else. [`slice::sort_by_key`] is a
/// STABLE sort, so within one bucket the original slot order survives unchanged — which is all
/// that is disassembled: the SCAN [`Grid::place`] runs inside one bucket is
/// [`super::slots::Grid::place`]'s own reconstruction, not this function's.
///
/// This is the whole reason order matters at all: two items competing for the SAME cell of a
/// group's grid, the one offered first wins it and the other lands however the grid still has
/// room for (or overflows if it does not).
#[must_use]
fn order_for_grid(mut items: Vec<(usize, &Carried)>) -> Vec<(usize, &Carried)> {
    items.sort_by_key(|(_, item)| kind_bucket(slots::kind_of(item).bits()));
    items
}

/// The bucket [`order_for_grid`] sorts by -- `0` first, `3` last.
fn kind_bucket(kind_bits: i32) -> u8 {
    match kind_bits {
        slots::kind::FIREARM => 0,
        slots::kind::GRENADE => 1,
        slots::kind::HANDHELD => 2,
        _ => 3,
    }
}

/// `(x + 10*cx, y + 10*cy, x + 10*(cx+w), y + 10*(cy+h))` — the pixel rectangle one placed item
/// occupies, from its group's own pixel origin (`origin` = [`Grid::region`]'s `x, y`, which is the
/// same pair [`SlotDef::region`] starts from) and its footprint in cells.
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

/// ⭐ ≙ `sub_485260`, ветка one_item (`+44 == 1`): бокс предмета центрируется в
/// прямоугольнике СЛОТА — `SetPos((groupW − 10·w)/2, (groupH − 10·h)/2)` (усечение к нулю,
/// как `idiv`). Возвращает готовый экранный прямоугольник от региона группы.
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

/// ⛔ M8/B3-1: the logical icon path for one carried item — `"pictures/interface/inventory/" +
/// item_shader + ".tga"`.
///
/// **`crate::level::hud`'s old doc named the wrong column.** It said `+64` (the field
/// `sub_466B30` reads for the weapon-in-hand icon) was `item_model`, on the strength of one
/// example (`amc4`) where `item_model` happens to resolve and `item_shader` happens not to. A
/// whole-corpus measurement against the KDR overlay (not the stock `datavz` the old doc was read
/// against) says the opposite: of 182 shipped items, `item_shader` resolves for 181 and
/// ⭐ KDR-120: цифра-подпись количества на иконке предмета ≙ `sub_52C1F0` (`0x52C1F0`).
///
/// [ДИЗ] Вида предмета (`SEItemView::ctor sub_4834C0`) создаёт ДОЧЕРНИЙ `Text`-виджет `"text"`
/// (`SEItemView+0x70`): шрифт `"oskar"`, цвет `56576`, прямоугольник — нижние 20 пикселей иконки,
/// `align = 3` = `BOTTOM|RIGHT`. Текст ему ставит `DragDropManager` слотом 5 (`sub_5B2E70` ->
/// `sub_4863E0` -> `Text::vt[41]`) — строку, которую построил `sub_52C1F0(буфер, thing)`:
/// `ostringstream`, `switch (sub_4FB390(info))` по классу `Info+0x14`, печать `<< [thing+0x18]`.
///
/// Классы, которые попадают в печать:
///
/// * `2` (ammo) — счёт обоймы, БЕЗУСЛОВНО (пустая обойма подписана `"0"`);
/// * `32` (medikit) — заряд, безусловно; `64` (money) — сумма, безусловно;
/// * `1` (weapon) — ЕДИНСТВЕННЫЙ условный: печать только если `thing+0x18 != 0` (надетая
///   обойма есть) И `[обойма+0x18] != 0` (в ней патроны); цифра — этот второй счёт. У порта
///   надетая обойма — `Weapon::ammo`, её счёт — `Weapon::rounds`;
/// * прочие классы — default-ветка: строка ПУСТА, виджет остаётся без текста.
///
/// Обновление: у оригинала слот 5 пересчитывает строку при создании вида и после каждой смены
/// содержимого; порт строит [`SlotLayout`] заново каждый кадр, так что подпись достаточно
/// посчитать здесь, из того же [`Carried`], из которого взяты footprint и иконка.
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

/// `item_model` for 45. See `crate::level::hud`'s corrected doc for the numbers in full, and
/// `crates/kdgame/tests/logic_slot_view.rs`'s corpus test for what pins them down.
///
/// Dispatches on the record the item actually names, in the same order [`super::slots::footprint`]
/// does (a weapon's OWN record wins over the cartridge loaded into it) — the two must agree, since
/// they read the same `common` columns of the same record. `None` when the item names no record at
/// all, or when its `item_shader` cell is empty; a caller draws [`WRONG_IMAGE`] then.
#[must_use]
pub fn icon_path(item: &Carried, tables: &ItemTables) -> Option<String> {
    // ⭐ KDR-93: у денег в ресурсах КДР есть своя иконка
    // `Pictures/Interface/Inventory/equipment/money.tga` [ДАН] (рядом — родственная
    // `moneycase.tga`); строки `equipment/` в `kdgame.exe` нет — стем приходит из
    // ThingInfo, чьё построение для денег корпусом не прочитано, поэтому стем порта
    // поставлен прямо на файл ресурса. Промах загрузки закрывает [`WRONG_IMAGE`] —
    // та же ветка «картинки нет», что у `sub_4834C0` [аннотация 0x4834C0].
    if matches!(item, Carried::Money(_)) {
        return Some("pictures/interface/inventory/equipment/money.tga".to_owned());
    }
    // ⭐ KDR-101: стем иконки ключа -- колонка `item_shader` ЕГО строки `equipment.txt`,
    // не имя ключа. У оригинала путь вида строится из строки записи ThingInfo
    // (`SEItemView`, [аннотация 0x4834C0]: путь получает строку записи -- то, что вернул
    // `sub_537FC0` = запись+0x40 [ДИЗ 0x537FC0: `return this + 64`], заполненную
    // читателем таблицы записей `sub_544730` -- строки "equipment." /
    // "EquipmentInfoReader: " в нём же). [ВЫВ] колонка на записи+0x40 -- `item_shader`:
    // единственная иконная строка таблицы, и стемы всех ключей вида
    // `equipment/<файл>`, где `<файл>.tga` в ресурсах существует. [ДАН] ключи делят
    // иконки: `activity_key_1`/`activity_key_2` -> `equipment/crystall_key_1`,
    // `gann_key`/`troy_key`/`cybercenter_pass` -> `equipment/keylock`; имя и стем
    // совпадают только иногда (`picklock`). Имени без строки -- `None` ([`WRONG_IMAGE`]),
    // пустой стем -- `None`: те же ветки, что у табличных предметов ниже.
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

// ---------------------------------------------------------------------------------------------
// ⭐ Блок F: подсветка «патрон подходит стволу»
// ---------------------------------------------------------------------------------------------

/// ⭐ Блок F: какой из ЧЕТЫРЁХ готовых растров иконки показан.
///
/// У объекта вида предмета четыре текстуры, построенные ОДИН раз при его создании
/// (`0x484A70`/`0x484B50`/`0x484C30` — синтез, [`crate::level::ui::tint_icon_variant`]);
/// «подсветка» — это смена ИНДЕКСА `[view+0x5C + 4*idx]`, а не тонирование в кадре
/// ([ДИЗ] `0x48638F`: `push [ecx + eax*4 + 0x5C]`).
///
/// Индексы — значения, которые `sub_486360` кладёт в `[+0x6C]`; имена — суффиксы файлов, которые
/// оригинал ищет ПЕРЕД синтезом. ⛔ В ресурсах КДР файлов `*_hl*`/`*_grayed*`/`*_norank*` нет ни
/// одного, поэтому в этой игре всегда работает ветка синтеза.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconVariant {
    /// `0` — базовая картинка, как она лежит в `Pictures/Interface/Inventory/`.
    #[default]
    Base,
    /// `1`, суффикс `_hl` — ЖЁЛТЫЙ (`push 0xffff`, `0x484BED`). Предмет и предмет-интерес
    /// образуют пару «патрон + ствол».
    Highlight,
    /// `2`, суффикс `_grayed` — КРАСНЫЙ (`push 0xff`, `0x484B0D`). Бойцу не хватает силы или
    /// интеллекта. Перебивает [`IconVariant::Highlight`].
    Grayed,
    /// `3`, суффикс `_norank` — БЕЛЫЙ (`push 0xffffff`, `0x484CCE`).
    ///
    /// ⛔ **В инвентаре НЕДОСТИЖИМ.** `sub_486360` выбирает индекс двумя `cmovne` по битам `0x02`
    /// и `0x04`, и третьего бита у него нет вовсе — золотая таблица
    /// `icon_variant_index.tsv` показывает, что при любом из 20 наборов флагов ответ лежит в
    /// `0..=2`. Вариант относится к товару в магазине (`CommodityItem`, поле `+0x54`), и кто это
    /// поле пишет — **UNRESOLVED**. Порт СИНТЕЗИРУЕТ его (растр — часть доказанного алгоритма), но
    /// [`icon_variant`] его не выбирает.
    NoRank,
}

impl IconVariant {
    /// Номер слота в четвёрке текстур — то, что `sub_486360` пишет в `[+0x6C]`.
    #[must_use]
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

    /// Цвет заливки, которым синтез красит половину растра — RGB, уже развёрнутый из `COLORREF`.
    /// `None` у базовой картинки: её не красят вовсе.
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

/// Логическое имя растра варианта — базовое имя с суффиксом ПЕРЕД расширением, как называются
/// файлы, которые оригинал ищет до синтеза (`weapons/amcmk4.tga` → `weapons/amcmk4_hl.tga`).
///
/// [`IconVariant::Base`] возвращает имя без изменений. Имя без точки получает суффикс в конец —
/// путей без расширения [`icon_path`] не строит, но и падать тут не на чем.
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

/// `sub_52CC90` + `sub_52CC20` вместе — хватает ли бойцу силы И интеллекта на этот предмет.
///
/// Оба предиката уже сняты золотой таблицей (`slots_requirements.tsv`) и живут в
/// [`slots::meets_wisdom`]/[`slots::meets_strength`]; здесь только их конъюнкция, потому что
/// `sub_486360` получает ОДИН бит «требования не выполнены» и не различает, какое из двух.
#[must_use]
pub fn requirements_met(taker: &Taker, item: &ItemFacts) -> bool {
    slots::meets_wisdom(taker.wisdom, item.kind, item.wisdom)
        && slots::meets_strength(taker.strength, item.kind, item.strength)
}

/// Тип и калибр предмета так, как их прочитал бы `sub_52D030`: `[info+0x14]` и `f80`/`f94`.
///
/// В порте калибр — это колонка `caliber` строки `weapons.txt`/`ammunition.txt`
/// ([`crate::logic::items::WeaponInfo::caliber`], [`crate::logic::items::AmmoInfo::caliber`]);
/// у всего остального предиката калибра нет, и `f32::NAN` здесь — не «неизвестно», а значение,
/// которое НЕ РАВНО ничему, ровно как ведёт себя `ucomiss` оригинала.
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

/// `sub_52D030` (`0x52D030`) над предметами порта — «эти двое совместимая пара патрон/ствол».
///
/// Предикат СИММЕТРИЧЕН (вторая его половина — `sub_528780`, байт в байт первая с переставленными
/// аргументами), и сравнение калибров ТОЧНОЕ, без эпсилона: `ucomiss` + `lahf` + `test ah,0x44` +
/// `jnp`. Вся арифметика уже живёт в [`slots::ammo_fits_weapon`]; здесь только чтение таблиц.
#[must_use]
pub fn ammo_fits(a: &Carried, b: &Carried, tables: &ItemTables) -> bool {
    let (a_kind, a_caliber) = kind_and_caliber(a, tables);
    let (b_kind, b_caliber) = kind_and_caliber(b, tables);
    slots::ammo_fits_weapon(a_kind, a_caliber, b_kind, b_caliber)
}

/// ⭐ `sub_486360` (`0x486360`) — какой из четырёх растров показать для `item`.
///
/// ПОРЯДОК ОБЯЗАТЕЛЕН и доказан исполнением байтов
/// (`crates/kdgame/oracle/gold/icon_variant_index.tsv`): функция обнуляет индекс, затем
/// `cmovne` по биту `0x02` ставит `1`, затем `cmovne` по биту `0x04` ставит `2`. Второй `cmovne`
/// идёт ПОСЛЕ первого, поэтому **`_grayed` перебивает `_hl`**, а не наоборот.
///
/// * `taker` — боец, которому предмет принадлежит; `None` = экрана без выбранного бойца не
///   бывает, но раскладка товара на прилавке может не иметь его вовсе, и тогда требования не
///   проверяются (бит `0x04` никто не выставит).
/// * `interest` — предмет-«интерес»: тот, что игрок держит на курсоре, либо тот, над которым
///   курсор провисел дольше [`HIGHLIGHT_HOVER_SECONDS`] ([`IconInterest`]).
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
/// с ним иконки — `2.0` секунды.
///
/// [ДИЗ] `comiss` с `[0x682300]`, и четыре байта по этому адресу — `0x40000000` = `2.0f`.
/// Сравнение СТРОГОЕ (`ja`), поэтому ровно две секунды ещё не считаются.
pub const HIGHLIGHT_HOVER_SECONDS: f32 = 2.0;

/// ⭐ Блок F: «над чем висит курсор и как давно» — вход подсветки, которая пересчитывается
/// СОБЫТИЯМИ, а не каждым кадром.
///
/// События ровно три, и все три у оригинала: курсор провисел над предметом дольше
/// [`HIGHLIGHT_HOVER_SECONDS`]; курсор ушёл с предмета; предмет подняли на курсор (тогда он
/// «интерес» всё время перетаскивания — таймера в этой ветке нет вовсе).
///
/// ⚠️ Тип держит НЕ предмет, а его адрес в раскладке (`(группа, номер)`), по той же причине, по
/// которой [`CellMemory`] держит ячейку парой: раскладка пересобирается каждый кадр, а хранить
/// копию [`Carried`] значило бы дать ей пережить продажу предмета.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IconInterest {
    hovered: Option<(usize, usize)>,
    /// Момент, когда курсор встал на [`Self::hovered`]. Значим только пока тот `Some`.
    since_seconds: f32,
}

impl IconInterest {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Кадровое обновление: `hit` — предмет под курсором сейчас (`None` = курсор не над
    /// предметом), `now` — часы сцены.
    ///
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

    /// The corpus/live-data cases live in `tests/logic_slot_view.rs` (they need
    /// `ItemTables::load`); this is the part [`icon_path`] answers with no table at all.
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

    /// ⭐ KDR-93: у денег в ресурсах КДР есть собственная иконка -- полка окна банкомата
    /// рисует её, а не теряет предмет.
    #[test]
    fn money_icons_from_the_shipped_equipment_picture() {
        let tables = ItemTables::default();
        assert_eq!(
            icon_path(&Carried::Money(Some(1000)), &tables),
            Some("pictures/interface/inventory/equipment/money.tga".to_owned()),
        );
    }

    /// ⭐ KDR-101: стем иконки ключа -- колонка `item_shader` ЕГО строки `equipment.txt`.
    /// [ДАН] ключи делят иконки: `activity_key_1`/`activity_key_2` несут
    /// `equipment/crystall_key_1`, `gann_key`/`troy_key`/`cybercenter_pass` --
    /// `equipment/keylock`; имя ключа и стем совпадают только иногда (`picklock`).
    /// Имя без строки -- `None`, пустой стем -- `None`.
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

    /// An empty `item_shader` cell is `None`, not an empty-string path — the caller's own
    /// [`WRONG_IMAGE`] fallback depends on telling the two apart.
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

    /// The formula, joined: `item_shader` becomes the whole path, prefix and `.tga` included.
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

    /// [`item_rect`] on its own -- the same numbers `tests/logic_slot_view.rs`'s
    /// `item_rect_matches_the_authored_formula_exactly` checks through the public re-export, kept
    /// here too so `cargo test -p kdgame --lib slot_view` is not an empty gate.
    #[test]
    fn item_rect_is_the_authored_formula() {
        assert_eq!(
            item_rect((420, 309), Placed { x: 2, y: 1 }, (4, 3)),
            [440, 319, 480, 349]
        );
    }

    /// ⭐ Блок A: [`CellMemory`]'s own contract -- запись, чтение, гашение, `Fill`. Точные
    /// значения, обе стороны каждой границы (есть запись / нет записи), и отвергнутая гипотеза
    /// `assert_ne!`: ключ -- ПАРА, а не слот.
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

    /// ⭐ Блок F: два ствола и два патрона к ним, чтобы проверять [`icon_variant`] на настоящей
    /// паре калибров, а не на выдуманной.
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
        }
    }

    /// [`ammo_fits`] — симметричен, точен и знает только пару «патрон + ствол».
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

    /// ⭐ Порядок `sub_486360`: `_grayed` (бит `0x04`) перебивает `_hl` (бит `0x02`), а не
    /// наоборот. Отвергнутая гипотеза проверена явно.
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

    /// ⛔ `_norank` не выбирается ни при каких входах — [`IconVariant::NoRank`]'s own doc.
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

        // Курсор переехал на соседний предмет -- таймер с нуля.
        assert_eq!(interest.update(2.02, Some((0, 2))), None);
        assert_eq!(interest.update(4.03, Some((0, 2))), Some((0, 2)));

        // Ушёл с предметов вовсе.
        assert_eq!(interest.update(4.04, None), None);
        assert_eq!(interest.update(9.0, None), None);

        interest.update(9.0, Some((1, 0)));
        interest.clear();
        assert_eq!(interest.update(9.0, Some((1, 0))), None);
    }

    /// [`order_for_grid`]'s bucket order: firearm, grenade, `Handheld`, then everything else --
    /// [`kind_bucket`] is what a stable sort keys on, so this is the whole contract.
    #[test]
    fn kind_bucket_orders_firearm_before_grenade_before_handheld_before_the_rest() {
        assert!(kind_bucket(slots::kind::FIREARM) < kind_bucket(slots::kind::GRENADE));
        assert!(kind_bucket(slots::kind::GRENADE) < kind_bucket(slots::kind::HANDHELD));
        assert!(kind_bucket(slots::kind::HANDHELD) < kind_bucket(slots::kind::AMMO));
        assert!(kind_bucket(slots::kind::HANDHELD) < kind_bucket(slots::kind::ARMOR));
    }
}
