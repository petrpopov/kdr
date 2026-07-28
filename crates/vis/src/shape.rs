//! `Vis::Shape` (`[Vis.Shape]`, : Piece) — a renderable mesh piece. Serialized form == `Piece`
//! (its geometry lives in separate `Channel` objects that back-reference it). Golden-backed.

use crate::piece::PieceBody;
use std::any::Any;
use storage::class_info::ClassId;
use storage::persistent::Persistent;
use storage::slot::{ReadSlot, WriteSlot};
use storage::Result;

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub class: ClassId,
    pub body: PieceBody,
}

impl Shape {
    pub fn from_slot(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        Ok(Shape {
            class,
            body: PieceBody::from_slot(slot)?,
        })
    }
}

impl Persistent for Shape {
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
    use crate::optionset::OptionSet;
    use storage::slot::Ref;

    #[test]
    fn shape_roundtrips_as_a_piece() {
        let s = Shape {
            class: 14,
            body: PieceBody {
                name: "hull".into(),
                node_ref: Ref(1),
                material_ref: Ref(2),
                options: OptionSet::new(),
            },
        };
        let mut w = WriteSlot::new();
        s.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        assert_eq!(Shape::from_slot(s.class(), &mut r).expect("valid shape"), s);
    }
}
