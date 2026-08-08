//! Doors and lifts: the hex edges a usable object rewrites when it opens or shuts, and the one
//! runtime trigger recon found for it.
//!
//! Recon: `docs/audit/recon-doors.md`. Three things are settled by disassembly and are what this
//! module reproduces:
//!
//! * `sub_437170` (`0x437170`) is the ONLY function in the corpus that writes a hex's six stored
//!   edge costs. It writes `0` when opening and `100` when shutting, on the hex's own edge AND on
//!   the neighbour's return edge `(d + 3) % 6`;
//! * `sub_4370A0` (`0x4370A0`) is the per-object wrapper, and it calls `sub_437170` TWICE with
//!   opposite flags on two registries of cells keyed by the same object name;
//! * `sub_4368E0` (`Entity::ForceOpen`) has exactly one caller in the whole binary, and that
//!   caller is `sub_430BD0`, the explosion's damage function. **A blast near a door blows it
//!   open. That is the only door trigger the original was found to have.**
//!
//! What is deliberately NOT here, because recon did not resolve it (see
//! [`crate::logic::doors::LIMITS`] for the list the port has to answer for):
//!
//! * the "player clicked the door" path — `UseActivity`/`ObjectUseManager`/`EntityUseManager`/
//!   `PoL::DoorAct` were all read in full and none of them calls `DoorProperty::Toggle`
//!   (`sub_426740`) or `SetOpen` (`sub_426670`); both slots have NO direct callers at all;
//! * `usekey`/`usewisdom` — the strings are parsed by `DynObjectOldData::ReadVars` and nothing
//!   was found that reads them back;
//! * the SECOND cell registry (`dword_70FC4C+56`), which `sub_4370A0` drives in antiphase with
//!   the first. Which `.grid` cells land in which registry is decided at load by `sub_532750`,
//!   and that split is not established, so this port drives one registry — the door's own
//!   `ManObjName` cells — and leaves the other empty;
//! * the guard on the OPEN path of `sub_437170` (`sub_43A950(cell) == 0 && cell.room != neighbour
//!   .room` skips the write). The port's parsed `.grid` carries no room id at all, so the guard
//!   has nothing to test. The SHUT path has no such guard and is exact.

use super::grid::{Grid, EDGES};
use super::hex;
use std::collections::BTreeMap;

/// Edge cost that `sub_437170` writes for an OPEN edge.
pub const OPEN_COST: i32 = 0;

/// Edge cost it writes for a SHUT one. Above [`hex::MOVE_BLOCK_THRESHOLD`], so a shut door is a
/// wall to the pathfinder in the same breath.
pub const SHUT_COST: i32 = 100;

/// The unresolved parts of the door mechanism, spelled out so a reader of this module does not
/// have to infer them from what is missing. Referenced by the module doc.
pub const LIMITS: &[&str] = &[
    "player-initiated open/close: no caller of DoorProperty::Toggle/SetOpen exists in the corpus",
    "usekey / usewisdom: parsed, never read back",
    "the second cell registry (dword_70FC4C+56) driven in antiphase by sub_4370A0",
    "the open-path room-id guard in sub_437170 (the parsed .grid has no room id)",
    "the per-object 'a blast may not break this' bit (+401, from object data byte +24 & 0x80)",
];

/// The cells each named object governs — the port's stand-in for the registry `sub_532750` builds
/// at load, keyed the way `sub_4370A0` looks it up (by the owner's name).
///
/// Built from `ManObjName`, which the `.grid` parser already lower-cases exactly as `sub_532750`
/// does, so the lookup is case-insensitive by construction.
#[derive(Debug, Clone, Default)]
pub struct DoorCells {
    cells: BTreeMap<String, Vec<(usize, usize)>>,
}

impl DoorCells {
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let mut cells: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        for y in 0..grid.height {
            for x in 0..grid.width {
                let Some(name) = grid
                    .hex(x, y)
                    .and_then(|hex| grid.property_of(hex))
                    .map(|property| property.maneuver_object_name.as_str())
                    .filter(|name| !name.is_empty())
                else {
                    continue;
                };
                cells.entry(name.to_owned()).or_default().push((x, y));
            }
        }
        DoorCells { cells }
    }

    #[must_use]
    pub fn cells(&self, name: &str) -> &[(usize, usize)] {
        self.cells
            .get(&name.to_ascii_lowercase())
            .map_or(&[], Vec::as_slice)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.cells.keys().map(String::as_str)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

/// Rewrites the six edge costs of every listed hex, and the matching return edge of each
/// neighbour — `sub_437170` (`0x437170`), read from the disassembly:
///
/// ```text
/// v19 = 100; if (open) v19 = 0;
/// *(neighbourBase + 4 * ((dir + 3) % 6) + 20) = v19;
/// *(thisCellEdge) = v19;
/// ```
///
/// Both ends are written, which is why a door does not become a one-way wall. A neighbour off the
/// grid simply has no return edge to write; the original walks the same neighbour tables
/// (`dword_703FB0`) this port's [`hex::neighbour`] holds.
///
/// The OPEN path of the original additionally skips edges that cross a room boundary; see the
/// module doc for why that guard cannot be reproduced from the parsed `.grid`.
pub fn write_edges(grid: &mut Grid, cells: &[(usize, usize)], open: bool) {
    let cost = if open { OPEN_COST } else { SHUT_COST };
    for &(x, y) in cells {
        for dir in 0..EDGES {
            if let Some(index) = grid
                .index(x, y)
                .filter(|_| grid.hex(x, y).is_some())
                .and_then(|_| grid.index(x, y))
            {
                if let Some((nx, ny)) = hex::neighbour(x, y, dir) {
                    if let Some(neighbour) = grid.index(nx, ny) {
                        grid.hexes[neighbour].costs[hex::opposite(dir)] = cost;
                    }
                }
                grid.hexes[index].costs[dir] = cost;
            }
        }
    }
}

/// One usable object's runtime state — the fields of the owner class `off_6836D4` that the door
/// path actually reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Door {
    /// `+8` of the owner, the key both cell registries are looked up by.
    pub name: String,
    /// `DoorProperty`'s own `+8`: the bool `IsClosed` (`sub_4265E0`) answers from.
    pub open: bool,
    /// The owner's `+400`: the persistent "has been forced" flag. `sub_4368E0` refuses to fire
    /// twice by testing it, and sets it on the way out; it is also what a save restores.
    pub forced: bool,
}

/// Every door of one level, plus the cells each of them governs.
///
/// The constructor `sub_436100` seals a newly built owner: registry `+44` gets `closed`, registry
/// `+56` gets `open`. This port drives only the first, so every door starts SHUT — which is also
/// what the shipped grids already spell, since the door cells' authored edge costs are the closed
/// ones.
#[derive(Debug, Clone, Default)]
pub struct Doors {
    cells: DoorCells,
    doors: BTreeMap<String, Door>,
}

impl Doors {
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let cells = DoorCells::from_grid(grid);
        let doors = cells
            .names()
            .map(|name| {
                (
                    name.to_owned(),
                    Door {
                        name: name.to_owned(),
                        open: false,
                        forced: false,
                    },
                )
            })
            .collect();
        Doors { cells, doors }
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Door> {
        self.doors.get(&name.to_ascii_lowercase())
    }

    #[must_use]
    pub fn cells(&self) -> &DoorCells {
        &self.cells
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.doors.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.doors.is_empty()
    }

    /// ≙ `Entity::ForceOpen` (`sub_4368E0`) composed with `DoorProperty::ForceOpen`
    /// (`sub_426660`) and `sub_4370A0`: set the bool, write the cells open, latch the persistent
    /// flag.
    ///
    /// Answers `false` — changing nothing — when the door is unknown or `forced` is already set,
    /// which is the original's own guard (`byte(base+400) == 0`) and is what keeps one explosion
    /// from re-opening the same door on every body it damages.
    ///
    /// The original has a second condition, `byte(base+401) != 0`, an object-data bit meaning
    /// "a blast may break this one". Its source property is unresolved (see [`LIMITS`]), so this
    /// port opens every door it reaches instead of some of them.
    pub fn force_open(&mut self, name: &str, grid: &mut Grid) -> bool {
        let key = name.to_ascii_lowercase();
        let Some(door) = self.doors.get_mut(&key) else {
            return false;
        };
        if door.forced {
            return false;
        }
        door.open = true;
        door.forced = true;
        write_edges(grid, self.cells.cells(&key), true);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Hex, HexProperty};

    /// A 3x3 grid where the middle hex is a door called `door4` and everything is walled.
    fn walled_grid() -> Grid {
        let mut hexes = Vec::new();
        for y in 0..3usize {
            for x in 0..3usize {
                hexes.push(Hex {
                    center: [x as f32, y as f32, 0.0],
                    costs: [SHUT_COST; EDGES],
                    property: (x == 1 && y == 1).then_some(0),
                });
            }
        }
        Grid {
            level: "test".to_owned(),
            width: 3,
            height: 3,
            hex_size: 1.0,
            hexes,
            properties: vec![HexProperty {
                maneuver_object_name: "door4".to_owned(),
                maneuver_dynamic_maneuverability: 1,
                ..HexProperty::default()
            }],
        }
    }

    #[test]
    fn opening_writes_both_ends_of_every_edge() {
        let mut grid = walled_grid();
        let cells = DoorCells::from_grid(&grid);
        assert_eq!(cells.cells("Door4"), [(1, 1)], "lookup is case-insensitive");
        write_edges(&mut grid, &[(1, 1)], true);
        let centre = grid.index(1, 1).unwrap();
        assert_eq!(grid.hexes[centre].costs, [OPEN_COST; EDGES]);
        // ...and every neighbour's RETURN edge, which is the half a one-sided write would miss:
        // without it the door would be a one-way wall.
        for dir in 0..EDGES {
            let (nx, ny) = hex::neighbour(1, 1, dir).expect("interior hex has six neighbours");
            let neighbour = grid.index(nx, ny).expect("inside a 3x3");
            assert_eq!(
                grid.hexes[neighbour].costs[hex::opposite(dir)],
                OPEN_COST,
                "return edge of direction {dir}"
            );
            // Only the return edge moved; the neighbour's other five are untouched.
            let moved = grid.hexes[neighbour]
                .costs
                .iter()
                .filter(|&&cost| cost == OPEN_COST)
                .count();
            assert_eq!(moved, 1, "neighbour of direction {dir}");
        }
    }

    #[test]
    fn shutting_writes_the_wall_cost_back_on_both_ends() {
        let mut grid = walled_grid();
        write_edges(&mut grid, &[(1, 1)], true);
        write_edges(&mut grid, &[(1, 1)], false);
        let centre = grid.index(1, 1).unwrap();
        assert_eq!(grid.hexes[centre].costs, [SHUT_COST; EDGES]);
        let (nx, ny) = hex::neighbour(1, 1, 0).unwrap();
        let neighbour = grid.index(nx, ny).unwrap();
        assert_eq!(grid.hexes[neighbour].costs[hex::opposite(0)], SHUT_COST);
        // The two costs are the two the original writes, and they are NOT interchangeable: `100`
        // is above the pathfinder's block threshold and `0` is free.
        assert_eq!((OPEN_COST, SHUT_COST), (0, 100));
        assert_eq!(
            (
                SHUT_COST >= hex::MOVE_BLOCK_THRESHOLD,
                OPEN_COST >= hex::MOVE_BLOCK_THRESHOLD
            ),
            (true, false),
            "a shut edge must read as a wall and an open one must not"
        );
    }

    #[test]
    fn an_edge_off_the_grid_is_simply_not_written() {
        // Corner hex: three of its six neighbours are outside. The write must not panic and must
        // still open the corner's own six edges.
        let mut grid = walled_grid();
        write_edges(&mut grid, &[(0, 0)], true);
        let corner = grid.index(0, 0).unwrap();
        assert_eq!(grid.hexes[corner].costs, [OPEN_COST; EDGES]);
    }

    #[test]
    fn a_blast_opens_a_door_once_and_only_once() {
        let mut grid = walled_grid();
        let mut doors = Doors::from_grid(&grid);
        assert_eq!(doors.len(), 1);
        assert_eq!(doors.get("door4").map(|door| door.open), Some(false));

        assert!(doors.force_open("Door4", &mut grid), "first blast opens it");
        let centre = grid.index(1, 1).unwrap();
        assert_eq!(grid.hexes[centre].costs, [OPEN_COST; EDGES]);
        let door = doors.get("door4").expect("door4");
        assert!(door.open && door.forced);

        // `sub_4368E0`'s `byte(base+400) == 0` guard: the second body the same explosion damages
        // must not re-run it.
        grid.hexes[centre].costs = [SHUT_COST; EDGES];
        assert!(!doors.force_open("door4", &mut grid), "already forced");
        assert_eq!(
            grid.hexes[centre].costs, [SHUT_COST; EDGES],
            "a refused force writes nothing at all"
        );

        assert!(!doors.force_open("no such object", &mut grid));
    }

    /// A shipped grid, not a fixture: `h_house` really does name doors on its hexes, and opening
    /// one really does change what the pathfinder sees.
    #[test]
    fn the_shipped_grid_names_doors_on_real_hexes() {
        let base = std::path::PathBuf::from(
            std::env::var_os("KDR_GAME_DIR")
                .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
        );
        let path = base.join("Data_unpacked/kdr_maps/Models/h_house.grid");
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let mut grid = Grid::parse("h_house", &bytes).expect("h_house.grid parses");
        let mut doors = Doors::from_grid(&grid);
        assert!(doors.len() >= 2, "h_house names more than one door");
        // `edoor` is placed twice in `h_house` (see `logic::objects`), so both placements' hexes
        // land under one key -- the original's registry is keyed by name too, and shares them.
        let named: Vec<&str> = doors.cells().names().collect();
        assert!(named.contains(&"edoor"), "names: {named:?}");
        let cells = doors.cells().cells("edoor").to_vec();
        assert!(!cells.is_empty());
        // Before: at least one of those hexes is walled on at least one edge (that is what a door
        // hex is). After: none of them is.
        let blocked_before = cells
            .iter()
            .filter(|&&(x, y)| {
                grid.hex(x, y)
                    .is_some_and(|hex| hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD))
            })
            .count();
        assert!(blocked_before > 0, "a shut door blocks something");
        assert!(doors.force_open("edoor", &mut grid));
        let blocked_after = cells
            .iter()
            .filter(|&&(x, y)| {
                grid.hex(x, y)
                    .is_some_and(|hex| hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD))
            })
            .count();
        assert_eq!(blocked_after, 0, "a forced door blocks nothing");
        assert_ne!(blocked_before, blocked_after);
    }
}
