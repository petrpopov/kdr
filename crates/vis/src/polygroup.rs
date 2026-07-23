//! `Vis::PolyGroup` (`[Vis.PolyGroup]`) — a named group of polygon ids <-> owning pieces. Wire
//! (RECON §5): name (lower-cased on read), `[u32 count]`, then `count × { piece_ref(ref), u16 }`.
//! Map-absent -> synthetic round-trip only (KNOWN_DIVERGENCES).

use std::any::Any;
use storage::class_info::ClassId;
use storage::persistent::Persistent;
use storage::slot::{ReadSlot, Ref, WriteSlot};

/// One (owning piece, polygon id) pair. 6 bytes on the wire: ref(4) + u16(2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolyId {
    pub piece_ref: Ref,
    pub poly_id: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PolyGroup {
    pub class: ClassId,
    pub name: String,
    pub polys: Vec<PolyId>,
}

impl PolyGroup {
    pub fn from_slot(class: ClassId, slot: &mut ReadSlot) -> Self {
        // The original lower-cases the name in a `tolower` loop on read.
        let name = slot.read_string().expect("polygroup name").to_lowercase();
        let count = slot.read_u32().expect("polygroup count") as usize;
        let mut polys = Vec::with_capacity(count);
        for _ in 0..count {
            let piece_ref = slot.read_ref().expect("polyid piece_ref");
            let b = slot.read_bytes(2).expect("polyid u16");
            polys.push(PolyId {
                piece_ref,
                poly_id: u16::from_le_bytes([b[0], b[1]]),
            });
        }
        PolyGroup { class, name, polys }
    }
}

impl Persistent for PolyGroup {
    fn class(&self) -> ClassId {
        self.class
    }
    fn store(&self, slot: &mut WriteSlot) {
        slot.write_string(&self.name);
        slot.write_u32(self.polys.len() as u32);
        for p in &self.polys {
            slot.write_ref(p.piece_ref);
            slot.write_bytes(&p.poly_id.to_le_bytes());
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(g: &PolyGroup) -> (PolyGroup, Vec<u8>) {
        let mut w = WriteSlot::new();
        g.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        (PolyGroup::from_slot(g.class(), &mut r), body)
    }

    #[test]
    fn polygroup_roundtrips_lowercase_name() {
        let g = PolyGroup {
            class: 13,
            name: "floor".into(), // already lowercase -> exact identity
            polys: vec![
                PolyId {
                    piece_ref: Ref(1),
                    poly_id: 0,
                },
                PolyId {
                    piece_ref: Ref(2),
                    poly_id: 65535,
                },
            ],
        };
        let (back, body) = roundtrip(&g);
        assert_eq!(back, g);
        // "floor\0"(6) + count(4) + 2*(ref 4 + u16 2) = 6 + 4 + 12 = 22
        assert_eq!(body.len(), 6 + 4 + 12);
    }

    #[test]
    fn from_slot_lowercases_the_name() {
        // Emit a blob with an UPPERCASE name, then restore -> name is lower-cased.
        let mut w = WriteSlot::new();
        w.write_string("MixedCase");
        w.write_u32(0);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        let g = PolyGroup::from_slot(13, &mut r);
        assert_eq!(g.name, "mixedcase");
        // and re-store is now idempotent (name already lowercased)
        let (again, _) = roundtrip(&g);
        assert_eq!(again, g);
    }
}
