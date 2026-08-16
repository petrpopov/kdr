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

/// The outcome of leaving `level` through exit slot `slot` (1..=8) — pure decision logic, with no
/// scene or GPU dependency, so a caller (in practice `GameScene`'s key handler) only has to
/// translate one of these variants into an action rather than re-deriving the rules itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitOutcome {
    /// The slot names no destination: `levels.txt` says `none` for it, the slot number is outside
    /// `1..=8`, or `level` has no row in the table at all. Not an error — most levels only use a
    /// handful of their eight slots.
    NoExit,
    /// `exit_N` names a real row of `levels.txt`, but that row's map ships no `.mllev`. Measured
    /// over the corpus (`logic_transitions.rs`'s gate), this is the dead *Power of Law: Missions*
    /// campaign (27 of the table's 58 rows) — and it turns out NONE of the 87 exits out of a
    /// shipped, playable level ever reaches it; every dead-campaign exit originates from another
    /// dead-campaign row. So this variant exists for robustness against future/modded data rather
    /// than anything the shipped corpus exercises, and the caller must not fail the level over
    /// it: nothing loads, and play stays on `level`.
    UnshippedDestination(String),
    /// The exit leads to a level that ships a `.mllev`. `crossing` is `None` for the shipped
    /// one-way crossings — the destination declares no `entry_N` naming `level` at all (7 of the
    /// corpus's 87 shipped-to-shipped exits, all out of the `*_temp`/`reactor` stubs) — in which
    /// case the destination still loads, just with the camera left at whatever pose `GameScene`'s
    /// own default (`Camera::from_bounds`) gives it.
    Arrives {
        destination: String,
        crossing: Option<Crossing>,
    },
}

/// Resolves "I'm on `level`, I take exit `slot`" into where that actually goes, composing
/// [`LevelEntry::exits`] with [`arrival`] the same way a caller would otherwise have to by hand at
/// every call site.
///
/// `is_shipped` decides whether a named destination has playable data. The production caller
/// passes something like `|name| assets.level_bytes(name).is_ok()`; a test passes a closure over a
/// small fixed set. Taking a predicate rather than a materialized list (contrast
/// [`LevelTable::playable`]'s `available: &[String]`) means resolving one exit never has to pay
/// for a directory scan just to answer one membership question.
#[must_use]
pub fn resolve_exit(
    table: &LevelTable,
    level: &str,
    slot: u8,
    is_shipped: impl Fn(&str) -> bool,
) -> ExitOutcome {
    let Some(source) = table.get(level) else {
        return ExitOutcome::NoExit;
    };
    let in_range = slot.checked_sub(1).map(usize::from).filter(|&i| i < SLOTS);
    let Some(destination) = in_range.and_then(|index| source.exits[index].as_deref()) else {
        return ExitOutcome::NoExit;
    };
    if !is_shipped(destination) {
        return ExitOutcome::UnshippedDestination(destination.to_owned());
    }
    ExitOutcome::Arrives {
        destination: destination.to_owned(),
        crossing: arrival(table, destination, level),
    }
}

/// The `Joint` bits the WHOLE party stands on — the original's own end-of-turn test for «может ли
/// отряд уйти с карты», bit for bit.
///
/// **[ДИЗ]** `sub_566740` (`0x566740`), the single xref of `gf_can_exit_level`:
///
/// ```text
/// 0x566824  or  edi, 0xffffffff        ; the accumulator starts ALL ONES
/// 0x5668a9  and edi, [eax + ecx*8 + 0xc] ; ... &= this body's hex's Joint  (property +12)
/// 0x566965  and edi, [eax + ecx*8 + 0xc] ; ... and again, for the second set it walks
/// 0x566977  test edi, edi   / je fail   ; a mask of 0 -> no exit
/// 0x56697b  cmp  edi, -1    / je fail   ; still all ones (nobody walked) -> no exit
/// ```
///
/// so it is an AND, not an OR: **every** member has to be standing on the same crossing patch, and
/// an empty party can never leave. The `-1` rejection is a separate instruction from the `0` one and
/// both are reproduced literally — a party whose every member somehow stood on a hex with every bit
/// set would still be refused, exactly as there.
///
/// The address arithmetic in those two lines is what pins `+12`: `lea ecx,[edx*8]; sub ecx,edx` then
/// `[... + ecx*8 + 0x10]` is a **56**-byte cell whose field `+16` is a property index, and
/// `lea ecx,[eax+eax*2]; add ecx,ecx` then `[... + ecx*8 + 0xc]` is a **48**-byte property record
/// whose field `+12` is read — the same 48-byte stride `sub_532750` allocates while parsing
/// `RegionName:` / `Joint:` / `DynHeight:` / `HeightObjName:` out of the `.grid`.
#[must_use]
pub fn shared_joint_mask(masks: impl IntoIterator<Item = u32>) -> Option<u32> {
    let mut mask = u32::MAX;
    for member in masks {
        mask &= member;
    }
    if mask == 0 || mask == u32::MAX {
        return None;
    }
    Some(mask)
}

/// The crossing-point slots a `Joint` mask names, lowest bit first, clamped to the `1..=SLOTS` the
/// table actually has columns for.
///
/// The original hands the whole mask to one virtual call (`dword_70FD74` slot `9`, `[vtbl+0x24]`)
/// and lets the level manager answer; `sub_526E50` — the builder of the on-map exit highlight —
/// shows how that answer is composed, asking the SAME slot once per single bit (`v1 = 1`, then
/// `__ROL4__(v1, 1)`, eight times). So a caller here walks the bits and takes the first that leads
/// anywhere. No shipped `.grid` block sets more than one bit ([`CrossingPoints::from_grid`]'s own
/// doc), so the order only ever matters to modded data.
pub fn slots_of_mask(mask: u32) -> impl Iterator<Item = u8> {
    (1..=SLOTS as u8).filter(move |slot| mask & (1 << (slot - 1)) != 0)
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

    /// `resolve_exit`'s `is_shipped` closures below always accept `china_town`/`h_house` and
    /// reject `mutant_city`, mirroring `LevelTable::playable`'s corpus fact that the unshipped
    /// Power of Law rows are named but absent.
    fn only_ships(names: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |name| names.contains(&name)
    }

    #[test]
    fn a_none_slot_resolves_to_no_exit() {
        let table = table(&[level_row(
            "h_house",
            [
                ("china_town", "china_town"),
                ("none", "none"),
                ("none", "none"),
            ],
        )]);
        assert_eq!(
            resolve_exit(&table, "h_house", 2, only_ships(&["china_town"])),
            ExitOutcome::NoExit
        );
    }

    #[test]
    fn an_out_of_range_slot_resolves_to_no_exit() {
        let table = table(&[level_row(
            "h_house",
            [
                ("china_town", "china_town"),
                ("none", "none"),
                ("none", "none"),
            ],
        )]);
        // Slots are 1..=8; 0 and 9 are both outside that range rather than wrapping into slot 1.
        assert_eq!(
            resolve_exit(&table, "h_house", 0, only_ships(&["china_town"])),
            ExitOutcome::NoExit
        );
        assert_eq!(
            resolve_exit(&table, "h_house", 9, only_ships(&["china_town"])),
            ExitOutcome::NoExit
        );
    }

    #[test]
    fn a_level_absent_from_the_table_resolves_to_no_exit() {
        let table = table(&[level_row(
            "h_house",
            [
                ("china_town", "china_town"),
                ("none", "none"),
                ("none", "none"),
            ],
        )]);
        assert_eq!(
            resolve_exit(&table, "not_a_level", 1, only_ships(&["china_town"])),
            ExitOutcome::NoExit
        );
    }

    #[test]
    fn an_exit_into_unshipped_data_is_reported_and_not_an_arrival() {
        let table = table(&[level_row(
            "h_house",
            [("mutant_city", "none"), ("none", "none"), ("none", "none")],
        )]);
        assert_eq!(
            resolve_exit(&table, "h_house", 1, only_ships(&["h_house"])),
            ExitOutcome::UnshippedDestination("mutant_city".to_owned())
        );
    }

    #[test]
    fn a_two_way_exit_arrives_with_a_crossing_that_leads_back() {
        let table = table(&[
            level_row(
                "h_house",
                [
                    ("china_town", "china_town"),
                    ("none", "none"),
                    ("none", "none"),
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
        let outcome = resolve_exit(&table, "h_house", 1, only_ships(&["h_house", "china_town"]));
        assert_eq!(
            outcome,
            ExitOutcome::Arrives {
                destination: "china_town".to_owned(),
                crossing: Some(Crossing {
                    point: 2,
                    leads_back: true,
                }),
            }
        );
    }

    #[test]
    fn an_exit_whose_destination_declares_no_entry_arrives_with_no_crossing() {
        // lift_temp -> bar: `bar` never names `lift_temp` in any entry_N (module doc, the shipped
        // `*_temp` stub pattern), so there is nowhere on `bar` to aim the camera at, even though
        // the map itself loads fine.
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
        let outcome = resolve_exit(&table, "lift_temp", 1, only_ships(&["lift_temp", "bar"]));
        assert_eq!(
            outcome,
            ExitOutcome::Arrives {
                destination: "bar".to_owned(),
                crossing: None,
            }
        );
    }

    // ---------------------------------------------------------------------------------------------
    // shared_joint_mask -- `sub_566740`'s accumulator, both rejections and the AND itself. A mutant
    // that swapped `&=` for `|=` has to die here: `[0x1, 0x2]` is the discriminating pair (AND `0`,
    // OR `0x3`), and so is `[0x1, 0x0]` (AND `0`, OR `0x1`).
    // ---------------------------------------------------------------------------------------------

    #[test]
    fn one_body_on_a_crossing_hex_names_that_crossing() {
        assert_eq!(shared_joint_mask([0x4]), Some(0x4));
    }

    #[test]
    fn the_whole_party_has_to_share_one_crossing() {
        assert_eq!(shared_joint_mask([0x2, 0x2, 0x2]), Some(0x2));
        // One member on a DIFFERENT crossing: AND is 0, and an OR would have said `0x3`.
        assert_eq!(shared_joint_mask([0x1, 0x2]), None);
        // One member off the patch entirely (`Joint:0x0`) -- the same refusal, and the case the
        // live-run report is about ("довёл ОДНОГО бойца до стыка").
        assert_eq!(shared_joint_mask([0x1, 0x0]), None);
        assert_eq!(shared_joint_mask([0x0]), None);
    }

    #[test]
    fn an_empty_party_can_never_leave() {
        // `edi` never gets ANDed with anything and stays `-1` -- `0x56697b cmp edi, -1 / je`.
        assert_eq!(shared_joint_mask(std::iter::empty()), None);
        // ...and the accumulator's own sentinel is rejected even if a mask really were all ones.
        assert_eq!(shared_joint_mask([u32::MAX, u32::MAX]), None);
    }

    // ---------------------------------------------------------------------------------------------
    // slots_of_mask -- bit N-1 is slot N, and nothing above SLOTS is a slot at all.
    // ---------------------------------------------------------------------------------------------

    #[test]
    fn a_bit_maps_to_its_one_based_slot() {
        assert_eq!(slots_of_mask(0x1).collect::<Vec<_>>(), [1]);
        assert_eq!(slots_of_mask(0x20).collect::<Vec<_>>(), [6]);
        assert_eq!(slots_of_mask(0x80).collect::<Vec<_>>(), [8]);
    }

    #[test]
    fn several_bits_come_out_lowest_first_and_bits_past_the_table_are_dropped() {
        assert_eq!(slots_of_mask(0x1 | 0x8).collect::<Vec<_>>(), [1, 4]);
        // `SLOTS` is 8, so bit 8 (`0x100`) names no column of `levels.txt`.
        assert_eq!(slots_of_mask(0x100).count(), 0);
        assert_eq!(slots_of_mask(0x100 | 0x2).collect::<Vec<_>>(), [2]);
        assert_eq!(slots_of_mask(0).count(), 0);
    }
}
