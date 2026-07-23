//! `Vis::OptionSet` — an embedded key/value bag (inside Node/Piece/Material). NOT a persistent
//! object; it (de)serializes via `store`/`from_slot` over the parent's slot. Wire:
//! `[u32 count]` then per entry `[cstr name][u32 tag][value]`.
//!
//! We preserve WIRE ORDER (an ordered `Vec`), not the original STLport hash-bucket order, so a
//! restore->store is byte-exact by construction. This is empirically confirmed: all 5750 shipped
//! `[Vis.Shape]` OptionSets are non-empty and round-trip byte-exact; the value kinds/tags absent
//! from shipped Shape data are covered by synthetic round-trip only (see KNOWN_DIVERGENCES).

use crate::algebra::Vector3;
use storage::slot::{ReadSlot, WriteSlot};

/// One option's typed value, tagged on the wire by a `u32` (RECON §5):
/// `0`=>vec3 (12B), `1|3|4`=>scalar (raw 4B; bool/int/float labelling deferred — doesn't affect
/// bytes), `2`=>string, `0xFFFF_FFFF`=>null.
#[derive(Debug, Clone, PartialEq)]
pub enum OptionValue {
    Vec3(Vector3),
    /// Tags 1/3/4 are three 4-byte scalars (bool/integer/float — all 4 bytes, so byte-identical
    /// regardless of which). We keep the exact `tag` so a re-store reproduces it verbatim.
    Scalar {
        tag: u32,
        bytes: [u8; 4],
    },
    Str(String),
    Null,
}

/// An ordered list of `(name, value)` entries — order = wire order (byte-exact round-trip).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OptionSet {
    pub entries: Vec<(String, OptionValue)>,
}

impl OptionSet {
    pub fn new() -> Self {
        OptionSet {
            entries: Vec::new(),
        }
    }

    /// Deserialize from the parent object's read slot.
    pub fn from_slot(slot: &mut ReadSlot) -> Self {
        let count = slot.read_u32().expect("OptionSet count");
        let mut entries = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let name = slot.read_string().expect("option name");
            let tag = slot.read_u32().expect("option tag");
            let value = match tag {
                0 => OptionValue::Vec3(Vector3::from_le_bytes(
                    slot.read_bytes(Vector3::BYTES).expect("option vec3"),
                )),
                1 | 3 | 4 => {
                    let b = slot.read_bytes(4).expect("option scalar");
                    OptionValue::Scalar {
                        tag,
                        bytes: [b[0], b[1], b[2], b[3]],
                    }
                }
                2 => OptionValue::Str(slot.read_string().expect("option string")),
                0xFFFF_FFFF => OptionValue::Null,
                other => panic!("unknown OptionSet tag {other}"),
            };
            entries.push((name, value));
        }
        OptionSet { entries }
    }

    /// Serialize into the parent object's write slot (same order it was read).
    pub fn store(&self, slot: &mut WriteSlot) {
        slot.write_u32(self.entries.len() as u32);
        for (name, value) in &self.entries {
            slot.write_string(name);
            match value {
                OptionValue::Vec3(v) => {
                    slot.write_u32(0);
                    slot.write_bytes(&v.to_le_bytes());
                }
                OptionValue::Scalar { tag, bytes } => {
                    slot.write_u32(*tag);
                    slot.write_bytes(bytes);
                }
                OptionValue::Str(s) => {
                    slot.write_u32(2);
                    slot.write_string(s);
                }
                OptionValue::Null => {
                    slot.write_u32(0xFFFF_FFFF);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(os: &OptionSet) -> (OptionSet, Vec<u8>) {
        let mut w = WriteSlot::new();
        os.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        (OptionSet::from_slot(&mut r), body)
    }

    #[test]
    fn empty_optionset_is_just_a_zero_count() {
        let os = OptionSet::new();
        let (back, body) = roundtrip(&os);
        assert_eq!(body, vec![0, 0, 0, 0]); // [u32 count = 0]
        assert_eq!(back, os);
    }

    #[test]
    fn all_five_value_kinds_roundtrip_in_order() {
        let os = OptionSet {
            entries: vec![
                ("pos".into(), OptionValue::Vec3(Vector3([1.0, 2.0, 3.0]))),
                (
                    "flag".into(),
                    OptionValue::Scalar {
                        tag: 1,
                        bytes: [1, 0, 0, 0],
                    },
                ),
                (
                    "count".into(),
                    OptionValue::Scalar {
                        tag: 3,
                        bytes: [7, 0, 0, 0],
                    },
                ),
                (
                    "amount".into(),
                    OptionValue::Scalar {
                        tag: 4,
                        bytes: 0.5f32.to_le_bytes(),
                    },
                ),
                ("label".into(), OptionValue::Str("hello".into())),
                ("missing".into(), OptionValue::Null),
            ],
        };
        let (back, _) = roundtrip(&os);
        assert_eq!(back, os);
    }

    #[test]
    fn store_is_byte_identical_after_reparse() {
        let os = OptionSet {
            entries: vec![("k".into(), OptionValue::Str("v".into()))],
        };
        let (back, body1) = roundtrip(&os);
        let mut w = WriteSlot::new();
        back.store(&mut w);
        assert_eq!(w.into_bytes(), body1); // restore->store reproduces the exact bytes
    }
}
