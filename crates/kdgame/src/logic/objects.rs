//! Level objects: the typed view of a `.mllev` object placement's property strings.
//!
//! Every one of the corpus's 3420 placements carries `Name`, `name`, `floor`, `object`,
//! `box_size`, `solidobject`, `shadow` and `sounds`; the interesting ones add behaviour on top.
//! `DynObjectOldData::ReadVars` (`0x42B440`, and its twin `sub_429E20`) is the original's reader,
//! and its keyword list is exactly what [`LevelObject`] models:
//!
//! * `use` — makes the object usable AND names its caption: the value is a key into
//!   `Scripts/Logic/str_res.txt` (`uo_maindoor` → "Основной вход"). 544 placements on 31 maps.
//! * `usekey` — the `key(<name>)` item that opens it; `usewisdom` — the skill needed to hack it
//!   instead.
//! * `storage` / `database` — container and terminal contents, read as parameter strings
//!   (see [`super::params`]), NOT as item scripts.
//! * `crushtype` (or `crashtype`, which the engine accepts as an equal spelling) and `hitpoints` —
//!   destructibility.
//! * `sounds` — five `;`-separated slots.
//! * `animated`, `ghost`, `transparent`, `curstate`, `station` — flags; the last two are read by
//!   the engine but appear in no shipped map.
//!
//! Keys the engine never looks for are ignored here too, including the shipped typos `storagg`,
//! `hitponts`, `hitpoint`, `hiypoints`, `tranparent`, `usg` and `uss`: reading them would give
//! this port containers and hitpoints the original does not have.

use super::params::{DatabaseSpec, StorageSpec};
use crate::level::document::{LevelDocument, ObjectPlacement};
use vis::algebra::Matrix3;

/// Sound slots a `sounds=` property carries.
pub const SOUND_SLOTS: usize = 5;

/// `0x42BDD0`: `mov dword ptr [ebx + 0xb0], 0x96` — the `usewisdom` both `ReadVars` twins force
/// onto an object that names a `usekey` but no threshold of its own. Deliberately out of reach of
/// every `people.txt` `wisdom`, which is what makes such an object key-only.
pub const KEY_ONLY_WISDOM: i32 = 150;

/// What an object is made of, for destruction effects and sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrushType {
    Wood,
    Metal,
    Glass,
    Stone,
    Blast,
    /// `no` — indestructible.
    None,
    /// A spelling not in the shipped corpus; kept rather than silently mapped to `None`.
    Unknown,
}

impl CrushType {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "wood" => CrushType::Wood,
            "metal" => CrushType::Metal,
            "glass" => CrushType::Glass,
            "stone" => CrushType::Stone,
            "blast" => CrushType::Blast,
            "no" => CrushType::None,
            _ => CrushType::Unknown,
        }
    }
}

/// One placed object, with its behaviour resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelObject {
    /// `Name` — the editor identity, lower-cased so it compares directly against a `.grid`
    /// block's `ManObjName`/`HeightObjName` (which the original lower-cases on read).
    pub name: String,
    /// `name` — the mesh instance name (`Mesh_DynamicObj43_hhb1door_1shad_1`).
    pub mesh_name: String,
    /// `floor` — which storey the object belongs to.
    pub floor: Option<u32>,
    /// `use` — the `str_res.txt` caption key; `Some` means the object can be used at all.
    pub use_label: Option<String>,
    /// `usekey` — the key item that opens it.
    pub use_key: Option<String>,
    /// `usewisdom` — the skill threshold for hacking it open; `0` when unset **and the object
    /// names no key**, `150` when it names one (see [`LevelObject::from_placement`]).
    pub use_wisdom: i32,
    /// `storage` — container contents and capacity.
    pub storage: Option<StorageSpec>,
    /// `database` — terminal contents.
    pub database: Option<DatabaseSpec>,
    /// `hitpoints`.
    pub hitpoints: Option<i32>,
    /// `crushtype`/`crashtype`.
    pub crush_type: CrushType,
    /// `sounds` split on `;`, trimmed; short lists leave the remaining slots empty.
    pub sounds: [String; SOUND_SLOTS],
    /// `animated=auto`.
    pub animated: bool,
    /// `ghost=yes` — walk-through.
    pub ghost: bool,
    /// `transparent=yes`.
    pub transparent: bool,
    /// `box_size=vector3(x,y,z)` as authored by the editor.
    pub box_size: Option<[f32; 3]>,
    /// The placement's world transform, so a consumer need not go back to the document.
    pub world: Matrix3,
}

impl LevelObject {
    /// Build from one placement's properties.
    ///
    /// # B0.2: `usewisdom` is not simply what the map authored
    ///
    /// The tail of both `ReadVars` twins (`sub_42B440` at `0x42BDC7`, `sub_429E20` at the same
    /// place in its own body) raises the threshold for anything that names a key:
    ///
    /// ```text
    /// cmp dword ptr [ebx + 0xb0], 0     ; +176 = usewisdom
    /// jne skip
    /// mov dword ptr [ebx + 0xb0], 0x96  ; = 150
    /// ```
    ///
    /// — i.e. `if (!usekey.empty() && usewisdom == 0) usewisdom = 150;`, verified in bytes, not in
    /// Hex-Rays. The field's own default is `0`, written by the record's constructor
    /// (`sub_429750`: `*(this + 176) = 0`).
    ///
    /// It matters because `150` is above any character's `people.txt` `wisdom` (the shipped
    /// maximum is well under `100`), so a key-locked object cannot be picked open — while a `0`
    /// would let anyone through, since `sub_566F50`'s wisdom arm runs even when the key is missing
    /// and `0` passes for every body. Reading the key without this rule is what would make the
    /// gate in [`crate::logic::doors::use_permission`] a no-op on 40 of the corpus's 46 locks.
    #[must_use]
    pub fn from_placement(placement: &ObjectPlacement) -> Self {
        let property = |key: &str| placement.property(key).map(str::trim);
        let flag = |key: &str, truth: &str| property(key).is_some_and(|value| value == truth);

        let mut sounds: [String; SOUND_SLOTS] = Default::default();
        if let Some(value) = property("sounds") {
            for (slot, part) in sounds.iter_mut().zip(value.split(';')) {
                *slot = part.trim().to_owned();
            }
        }

        let use_key = property("usekey").map(str::to_owned);
        // `.parse().ok().unwrap_or(0)` reproduces the original's `istringstream >> int`: the one
        // shipped `usewisdom no` (a `redhot` placement) leaves the field at its constructed `0`
        // there, and at `0` here.
        let authored_wisdom = property("usewisdom")
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        let locked_by_key = use_key.as_deref().is_some_and(|key| !key.is_empty());

        LevelObject {
            name: property("Name").unwrap_or_default().to_ascii_lowercase(),
            mesh_name: property("name").unwrap_or_default().to_owned(),
            floor: property("floor").and_then(|value| value.parse().ok()),
            use_label: property("use").map(str::to_owned),
            use_wisdom: if authored_wisdom == 0 && locked_by_key {
                KEY_ONLY_WISDOM
            } else {
                authored_wisdom
            },
            use_key,
            storage: property("storage").map(StorageSpec::parse),
            database: property("database").map(DatabaseSpec::parse),
            hitpoints: property("hitpoints").and_then(|value| value.parse().ok()),
            // `crashtype` is not a typo the port tolerates — `DynObjectOldData::ReadVars` checks
            // both spellings in the same `if`, so the engine treats them as one key.
            crush_type: property("crushtype")
                .or_else(|| property("crashtype"))
                .map_or(CrushType::None, CrushType::parse),
            sounds,
            animated: flag("animated", "auto"),
            ghost: flag("ghost", "yes"),
            transparent: flag("transparent", "yes"),
            box_size: property("box_size").and_then(parse_vector3),
            world: placement.world,
        }
    }

    /// Whether the player can interact with it at all.
    #[must_use]
    pub fn is_usable(&self) -> bool {
        self.use_label.is_some()
    }

    /// Whether it holds items.
    #[must_use]
    pub fn is_container(&self) -> bool {
        self.storage
            .as_ref()
            .is_some_and(|storage| !storage.items.is_empty())
    }

    /// Whether it can be destroyed.
    #[must_use]
    pub fn is_destructible(&self) -> bool {
        !matches!(self.crush_type, CrushType::None | CrushType::Unknown)
            && self.hitpoints.is_some_and(|points| points > 0)
    }
}

/// Every object of one level, indexed the way the tactical grid addresses them.
#[derive(Debug, Clone, Default)]
pub struct LevelObjects {
    objects: Vec<LevelObject>,
}

impl LevelObjects {
    #[must_use]
    pub fn from_document(document: &LevelDocument) -> Self {
        LevelObjects {
            objects: document
                .object_placements
                .iter()
                .map(LevelObject::from_placement)
                .collect(),
        }
    }

    /// Objects sharing an editor name, in placement order.
    ///
    /// A plural lookup rather than a single one because names REPEAT: `h_house` places two
    /// different doors both called `edoor`, and a `.grid` block naming `edoor` therefore refers to
    /// whichever one covers those hexes.
    pub fn by_name<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a LevelObject> + 'a {
        self.objects
            .iter()
            .filter(move |object| object.name.eq_ignore_ascii_case(name))
    }

    pub fn iter(&self) -> impl Iterator<Item = &LevelObject> {
        self.objects.iter()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
}

/// `vector3(x,y,z)` → `[x, y, z]`.
fn parse_vector3(value: &str) -> Option<[f32; 3]> {
    let inner = value.trim().strip_prefix("vector3(")?.strip_suffix(')')?;
    let mut parts = inner.split(',');
    let mut vector = [0.0f32; 3];
    for slot in &mut vector {
        *slot = parts.next()?.trim().parse().ok()?;
    }
    parts.next().is_none().then_some(vector)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(properties: &[(&str, &str)]) -> ObjectPlacement {
        ObjectPlacement {
            path: "root/general/floors/floor1/object/Test".to_owned(),
            shared_mesh_index: 0,
            world: Matrix3([
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ]),
            properties: properties
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn reads_a_shipped_door() {
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "Door4"),
            ("box_size", "vector3(0.0641863,1.29947,2.04988)"),
            ("crushtype", "metal"),
            ("floor", "1"),
            ("hitpoints", "99"),
            ("use", "uo_maindoor"),
            (
                "sounds",
                "none;doors\\wood_door_03;doors\\wood_door_03;none;none",
            ),
            ("name", "Mesh_DynamicObj1_hhb1door_1shad_1"),
        ]));
        // Lower-cased so it matches the `.grid` side without a second normalisation step.
        assert_eq!(object.name, "door4");
        assert_eq!(object.floor, Some(1));
        assert_eq!(object.crush_type, CrushType::Metal);
        assert_eq!(object.hitpoints, Some(99));
        assert_eq!(object.use_label.as_deref(), Some("uo_maindoor"));
        assert_eq!(object.sounds[1], "doors\\wood_door_03");
        assert_eq!(object.sounds[4], "none");
        assert!(object.is_usable() && object.is_destructible());
        assert_eq!(object.box_size, Some([0.064_186_3, 1.299_47, 2.049_88]));
    }

    #[test]
    fn crashtype_is_an_accepted_spelling_not_a_typo() {
        // sub_42B440 tests `crushtype` and `crashtype` in one condition.
        let object = LevelObject::from_placement(&placement(&[("crashtype", "glass")]));
        assert_eq!(object.crush_type, CrushType::Glass);
    }

    #[test]
    fn the_shipped_typos_are_ignored_exactly_as_the_engine_ignores_them() {
        let object = LevelObject::from_placement(&placement(&[
            ("hitponts", "800"),
            ("storagg", "items(army_box_4), weight(100)"),
            ("tranparent", "yes"),
        ]));
        assert_eq!(object.hitpoints, None);
        assert!(object.storage.is_none());
        assert!(!object.transparent);
        assert!(!object.is_container());
    }

    #[test]
    fn a_container_carries_its_set_and_capacity() {
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "chest"),
            ("storage", "items(army_box_2),weight(90)"),
        ]));
        let storage = object.storage.as_ref().expect("storage");
        assert_eq!(storage.items, "army_box_2");
        assert_eq!(storage.weight, 90);
        assert!(object.is_container());
        // A container is not automatically usable: that takes a `use` caption.
        assert!(!object.is_usable());
    }

    #[test]
    fn a_locked_object_names_its_key_and_hack_threshold() {
        let object = LevelObject::from_placement(&placement(&[
            ("use", "uo_lockdoor"),
            ("usekey", "old_key"),
            ("usewisdom", "90"),
        ]));
        assert_eq!(object.use_key.as_deref(), Some("old_key"));
        assert_eq!(object.use_wisdom, 90);
    }

    #[test]
    fn an_indestructible_object_is_not_destructible_even_with_hitpoints() {
        let object =
            LevelObject::from_placement(&placement(&[("crushtype", "no"), ("hitpoints", "800")]));
        assert!(!object.is_destructible());
    }

    #[test]
    fn objects_with_the_same_name_are_all_reachable() {
        // h_house places two doors called `edoor`.
        let objects = LevelObjects {
            objects: vec![
                LevelObject::from_placement(&placement(&[("Name", "EDoor"), ("floor", "1")])),
                LevelObject::from_placement(&placement(&[("Name", "edoor"), ("floor", "2")])),
            ],
        };
        let floors: Vec<Option<u32>> = objects
            .by_name("edoor")
            .map(|object| object.floor)
            .collect();
        assert_eq!(floors, [Some(1), Some(2)]);
    }

    #[test]
    fn a_malformed_box_size_reads_as_absent() {
        let object = LevelObject::from_placement(&placement(&[("box_size", "vector3(1,2)")]));
        assert_eq!(object.box_size, None);
    }
}
