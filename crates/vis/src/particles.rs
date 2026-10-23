//! `Vis::Particles` (`[Vis.Particles]`, : Piece) — a particle-emitter piece. Serialized form ==
//! `Piece` (zero own fields). Map-absent -> synthetic round-trip only.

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
