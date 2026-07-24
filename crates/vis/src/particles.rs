//! `Vis::Particles` (`[Vis.Particles]`, : Piece) — a particle-emitter piece. Serialized form ==
//! `Piece` (zero own fields). Map-absent -> synthetic round-trip only (KNOWN_DIVERGENCES).

use crate::piece::PieceBody;
use std::any::Any;
use storage::class_info::ClassId;
use storage::persistent::Persistent;
use storage::slot::{ReadSlot, WriteSlot};
use storage::Result;

#[derive(Debug, Clone, PartialEq)]
pub struct Particles {
    pub class: ClassId,
    pub body: PieceBody,
}

impl Particles {
    pub fn from_slot(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        Ok(Particles {
            class,
            body: PieceBody::from_slot(slot)?,
        })
    }
}

impl Persistent for Particles {
    fn class(&self) -> ClassId {
        self.class
    }
    fn store(&self, slot: &mut WriteSlot) {
        self.body.store(slot);
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optionset::{OptionSet, OptionValue};
    use storage::slot::Ref;

    #[test]
    fn particles_roundtrips_with_populated_optionset() {
        let p = Particles {
            class: 12,
            body: PieceBody {
                name: "smoke".into(),
                node_ref: Ref::NULL,
                material_ref: Ref(5),
                options: OptionSet {
                    entries: vec![(
                        "rate".into(),
                        OptionValue::Scalar {
                            tag: 4,
                            bytes: 1.0f32.to_le_bytes(),
                        },
                    )],
                },
            },
        };
        let mut w = WriteSlot::new();
        p.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        assert_eq!(
            Particles::from_slot(p.class(), &mut r).expect("valid particles"),
            p
        );
    }
}
