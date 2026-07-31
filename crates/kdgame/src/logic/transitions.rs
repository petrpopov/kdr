//! Level-to-level transitions: which hexes are a crossing point, and which point a party arriving
//! from a given level lands on.
//!
//! The mechanism is not written down anywhere in the engine's strings, and was reconstructed from
//! the shipped data after the user described the in-game behaviour: you cross into a level, and
//! you can immediately walk back the way you came, because the arrival patch and the exit patch
//! are the same patch of ground.
//!
//! What the data says, measured over all 31 grids and 87 shipped transitions:
//!
//! * **`.grid`'s `Joint` field is a crossing-point number, as a bitmask** — `0x1` is point 1,
//!   `0x20` is point 6. On 30 of the 31 grids the set of bits present equals exactly the set of
//!   OCCUPIED slot numbers in `levels.txt`, `exit_N` and `entry_N` together — including the gaps:
//!   `hall` uses slots 3,4,5 and `reactor` uses `exit_2` + `entry_1`, and both grids carry
//!   precisely those bits. The one exception is `hall` itself, whose grid is byte-for-byte the
//!   layout of `hall_temp` (same 47×52 field), so it carries `hall_temp`'s five bits.
//! * **`entry_N` names the level you are ARRIVING FROM**, `exit_N` the level a crossing leads TO.
//!   For 70 of the 80 transitions whose destination declares an `entry`, the two slots coincide —
//!   the patch you land on is the patch that takes you back. The remaining ones are deliberately
//!   one-way (`reactor` → `final`, everything through the `*_temp` lift and hall stubs): the
//!   destination declares an `entry` but no matching `exit`.
//! * **A crossing point is 6 to 72 hexes** (median 27), and the smallest is exactly the size of a
//!   full party — six characters, six hexes.
//!
//! What this does NOT claim: how the engine picks WHICH hex of the patch each character takes.
//! The user recalls it as random. This module hands back the patch in grid order and leaves the
//! choice to the caller, rather than inventing a distribution.

use super::grid::Grid;
use super::levels::{LevelTable, SLOTS};
use std::collections::BTreeMap;

/// Crossing points of one level: point number (1..=8) → hex indices into [`Grid::hexes`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrossingPoints {
    points: BTreeMap<u8, Vec<usize>>,
}

impl CrossingPoints {
    /// Collect the hexes of every crossing point from a grid's `Joint` bitmasks.
    ///
    /// A hex belongs to point `N` when its property block's `Joint` has bit `N-1` set. No shipped
    /// block sets more than one bit, but a mask with several is honoured rather than dropped.
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let mut points: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
        for (at, hex) in grid.hexes.iter().enumerate() {
            let Some(property) = grid.property_of(hex) else {
                continue;
            };
            if property.joint == 0 {
                continue;
            }
            for slot in 1..=SLOTS as u8 {
                if property.joint & (1 << (slot - 1)) != 0 {
                    points.entry(slot).or_default().push(at);
                }
            }
        }
        CrossingPoints { points }
    }

    /// Hexes of one crossing point, in grid order.
    #[must_use]
    pub fn hexes(&self, point: u8) -> &[usize] {
        self.points.get(&point).map_or(&[], Vec::as_slice)
    }

    /// Point numbers this level actually has.
    pub fn numbers(&self) -> impl Iterator<Item = u8> + '_ {
        self.points.keys().copied()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.points.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
}

/// Where a party arriving from `from` lands, and where it can leave for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crossing {
    /// Slot number, 1-based — also the `Joint` bit that marks its hexes.
    pub point: u8,
    /// Whether that same point leads back where the party came from. False for the shipped
    /// one-way crossings.
    pub leads_back: bool,
}

/// The slot a party arriving on `level` from `from` should appear on.
///
/// `None` means the destination declares no `entry_N` for that source — which is the case for the
/// seven crossings out of the `*_temp` stub levels.
#[must_use]
pub fn arrival(table: &LevelTable, level: &str, from: &str) -> Option<Crossing> {
    let destination = table.get(level)?;
    let point = destination
        .entries
        .iter()
        .position(|entry| entry.as_deref().is_some_and(|name| name == from))?;
    let leads_back = destination.exits[point]
        .as_deref()
        .is_some_and(|name| name == from);
    Some(Crossing {
        point: point as u8 + 1,
        leads_back,
    })
}

/// The slot on `level` that leads to `to`.
#[must_use]
pub fn departure(table: &LevelTable, level: &str, to: &str) -> Option<u8> {
    let source = table.get(level)?;
    source
        .exits
        .iter()
        .position(|exit| exit.as_deref().is_some_and(|name| name == to))
        .map(|index| index as u8 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::Grid;

    const HEADER: &str = "level\tepisode\texit_1\tentry_1\texit_2\tentry_2\texit_3\tentry_3\t\
exit_4\tentry_4\texit_5\tentry_5\texit_6\tentry_6\texit_7\tentry_7\texit_8\tentry_8\t\
Longshot\tleft\ttop\tstep sounds\tLevelName";

    /// `slots` is `[(exit, entry); 3]`.
    fn level_row(name: &str, slots: [(&str, &str); 3]) -> String {
        format!(
            "{name}\t0\t{}\t{}\t{}\t{}\t{}\t{}\tnone\tnone\tnone\tnone\tnone\tnone\tnone\tnone\t\
none\tnone\tsky\t0\t0\t\"\"\tName",
            slots[0].0, slots[0].1, slots[1].0, slots[1].1, slots[2].0, slots[2].1
        )
    }

    fn table(rows: &[String]) -> LevelTable {
        let text = format!("{HEADER}\r\n{}\r\n", rows.join("\r\n"));
        LevelTable::parse(text.as_bytes()).expect("parse")
    }

    fn grid_with_joints(joints: &[u32]) -> Grid {
        let hexes: String = (0..joints.len())
            .map(|index| format!("{{({index} 0 0) (1 1 1 1 1 1) {index}}}\r\n"))
            .collect();
        let blocks: String = joints
            .iter()
            .map(|joint| {
                format!(
                    "---\r\nRegionName:\r\nJoint:{joint:#x}\r\nDynHeight:0\r\nHeightObjName:\r\n\
DynamicManeuverability:0\r\nManObjName:\r\nDynamicManeuverability:0\r\nPlaceInfo:0x0\r\n\
SideName:\r\nBirthFlags:0x0\r\nSubjName:\r\nSubjName:\r\nSubjName:\r\nSubjName:\r\nSubjName:\r\n"
                )
            })
            .collect();
        let text = format!(
            "Size:{} 1\r\nHexSize:1.0\r\n{hexes}PropsNum={}\r\n{blocks}",
            joints.len(),
            joints.len()
        );
        Grid::parse("test", text.as_bytes()).expect("parse grid")
    }

    #[test]
    fn a_joint_bit_marks_the_hexes_of_one_crossing_point() {
        let grid = grid_with_joints(&[0x1, 0x1, 0x4, 0x0]);
        let points = CrossingPoints::from_grid(&grid);
        assert_eq!(points.hexes(1), [0, 1]);
        assert_eq!(points.hexes(3), [2], "0x4 is point 3, not point 4");
        assert_eq!(points.hexes(2), [] as [usize; 0]);
        assert_eq!(points.numbers().collect::<Vec<_>>(), [1, 3]);
    }

    #[test]
    fn a_hex_with_several_bits_belongs_to_every_point_it_names() {
        // No shipped block does this; honouring it beats silently picking one.
        let points = CrossingPoints::from_grid(&grid_with_joints(&[0x1 | 0x8]));
        assert_eq!(points.hexes(1), [0]);
        assert_eq!(points.hexes(4), [0]);
    }

    #[test]
    fn arriving_lands_on_the_slot_whose_entry_names_the_source() {
        // h_house's shape: three symmetric neighbours.
        let table = table(&[
            level_row(
                "h_house",
                [
                    ("china_town", "china_town"),
                    ("freezone", "freezone"),
                    ("redhot", "redhot"),
                ],
            ),
            level_row(
                "china_town",
                [
                    ("freezone", "freezone"),
                    ("h_house", "h_house"),
                    ("none", "none"),
                ],
            ),
        ]);
        let crossing = arrival(&table, "china_town", "h_house").expect("arrival");
        assert_eq!(crossing.point, 2);
        assert!(crossing.leads_back, "the patch you land on takes you back");
        assert_eq!(departure(&table, "china_town", "h_house"), Some(2));
    }

    #[test]
    fn a_one_way_crossing_still_has_an_arrival_point() {
        // reactor → final: `final` declares entry_1=reactor but no exit back.
        let table = table(&[
            level_row(
                "reactor",
                [("none", "service"), ("final", "none"), ("none", "none")],
            ),
            level_row(
                "final",
                [("none", "reactor"), ("none", "none"), ("none", "none")],
            ),
        ]);
        let crossing = arrival(&table, "final", "reactor").expect("arrival");
        assert_eq!(crossing.point, 1);
        assert!(!crossing.leads_back);
        assert_eq!(departure(&table, "final", "reactor"), None);
    }

    #[test]
    fn a_destination_that_declares_no_entry_for_the_source_has_no_arrival_point() {
        // The `*_temp` stubs: `lift_temp` exits to `bar`, but `bar` never names `lift_temp`.
        let table = table(&[
            level_row(
                "lift_temp",
                [("bar", "none"), ("none", "none"), ("none", "none")],
            ),
            level_row(
                "bar",
                [("none", "none"), ("none", "none"), ("none", "none")],
            ),
        ]);
        assert_eq!(arrival(&table, "bar", "lift_temp"), None);
        assert_eq!(departure(&table, "lift_temp", "bar"), Some(1));
    }

    #[test]
    fn slots_are_matched_by_position_not_by_name_order() {
        // hall_temp really does exit through slot 1 to `hall` while arriving through slot 1 from
        // `police_dept`; the two lookups must not be conflated.
        let table = table(&[level_row(
            "hall_temp",
            [
                ("hall", "police_dept"),
                ("hall", "gigamarket"),
                ("none", "none"),
            ],
        )]);
        assert_eq!(
            arrival(&table, "hall_temp", "police_dept").map(|crossing| crossing.point),
            Some(1)
        );
        assert!(
            !arrival(&table, "hall_temp", "police_dept")
                .expect("arrival")
                .leads_back
        );
        assert_eq!(departure(&table, "hall_temp", "hall"), Some(1));
    }
}
