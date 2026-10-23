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
