//! `Vis::Piece` (`[Vis.Piece]`, abstract) shared body: name + node ref + material ref + OptionSet
//! (RECON §5). `Shape` and `Particles` inherit this verbatim (zero own serialized fields).

use crate::optionset::OptionSet;
use storage::slot::{ReadSlot, Ref, WriteSlot};

#[derive(Debug, Clone, PartialEq)]
pub struct PieceBody {
    pub name: String,
    pub node_ref: Ref,
    pub material_ref: Ref,
    pub options: OptionSet,
}

impl PieceBody {
    pub fn from_slot(slot: &mut ReadSlot) -> Self {
        let name = slot.read_string().expect("piece name");
        let node_ref = slot.read_ref().expect("piece node_ref");
        let material_ref = slot.read_ref().expect("piece material_ref");
        let options = OptionSet::from_slot(slot);
        PieceBody {
            name,
            node_ref,
            material_ref,
            options,
        }
    }
    pub fn store(&self, slot: &mut WriteSlot) {
        slot.write_string(&self.name);
        slot.write_ref(self.node_ref);
        slot.write_ref(self.material_ref);
        self.options.store(slot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piece_body_roundtrips() {
        let p = PieceBody {
            name: "mesh0".into(),
            node_ref: Ref(10),
            material_ref: Ref(20),
            options: OptionSet::new(),
        };
        let mut w = WriteSlot::new();
        p.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        assert_eq!(PieceBody::from_slot(&mut r), p);
        // "mesh0\0"(6) + node_ref(4) + material_ref(4) + OptionSet count(4) = 18
        assert_eq!(body.len(), 6 + 4 + 4 + 4);
    }
}
