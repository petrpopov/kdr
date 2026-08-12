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
use super::slots::{self, CellRect, Decorator, Grid, Placed, SlotDef, SlotTable, StrategyDef};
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
                        let [origin_x, origin_y, ..] = grid.region();
                        let icon =
                            icon_path(item, tables).unwrap_or_else(|| WRONG_IMAGE.to_owned());
                        items.push(SlotItem {
                            group: group_index,
                            inventory_slot: source_index,
                            cell,
                            footprint,
                            rect: item_rect((origin_x, origin_y), cell, footprint),
                            icon,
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
            let item_hit = group.items.iter().position(|item| {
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

/// ⛔ M8/B3-1: the logical icon path for one carried item — `"pictures/interface/inventory/" +
/// item_shader + ".tga"`.
///
/// **`crate::level::hud`'s old doc named the wrong column.** It said `+64` (the field
/// `sub_466B30` reads for the weapon-in-hand icon) was `item_model`, on the strength of one
/// example (`amc4`) where `item_model` happens to resolve and `item_shader` happens not to. A
/// whole-corpus measurement against the KDR overlay (not the stock `datavz` the old doc was read
/// against) says the opposite: of 182 shipped items, `item_shader` resolves for 181 and
/// `item_model` for 45. See `crate::level::hud`'s corrected doc for the numbers in full, and
/// `crates/kdgame/tests/logic_slot_view.rs`'s corpus test for what pins them down.
///
/// Dispatches on the record the item actually names, in the same order [`super::slots::footprint`]
/// does (a weapon's OWN record wins over the cartridge loaded into it) — the two must agree, since
/// they read the same `common` columns of the same record. `None` when the item names no record at
/// all, or when its `item_shader` cell is empty; a caller draws [`WRONG_IMAGE`] then.
#[must_use]
pub fn icon_path(item: &Carried, tables: &ItemTables) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{ItemCommon, WeaponInfo};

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
