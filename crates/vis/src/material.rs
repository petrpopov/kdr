//! `Vis::Material` (`[Vis.Material]`) — name + material/shader "body" string + OptionSet (RECON §5).

use crate::optionset::OptionSet;
use std::any::Any;
use storage::class_info::ClassId;
use storage::persistent::Persistent;
use storage::slot::{ReadSlot, WriteSlot};
use storage::Result;

#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub class: ClassId,
    pub name: String,
    /// The material/shader-def string (`getBody`/`setBody`). Every shipped value is empty; the
    /// non-empty format is opaque to us (a `vis_mesh`/renderer concern) — preserved verbatim.
    pub body: String,
    pub options: OptionSet,
}

impl Material {
    pub fn from_slot(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        let name = slot.read_string()?;
        let body = slot.read_string()?;
        let options = OptionSet::from_slot(slot)?;
        Ok(Material {
            class,
            name,
            body,
            options,
        })
    }
}

impl Persistent for Material {
    fn class(&self) -> ClassId {
        self.class
    }
    fn store(&self, slot: &mut WriteSlot) {
        slot.write_string(&self.name);
        slot.write_string(&self.body);
        self.options.store(slot);
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(m: &Material) -> Material {
        let mut w = WriteSlot::new();
        m.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        Material::from_slot(m.class(), &mut r).expect("valid material")
    }

    #[test]
    fn material_empty_body_matches_shipped_shape() {
        let m = Material {
            class: 10,
            name: "metal".into(),
            body: String::new(),
            options: OptionSet::new(),
        };
        let mut w = WriteSlot::new();
        m.store(&mut w);
        let body = w.into_bytes();
        // "metal\0"(6) + ""\0(1) + OptionSet count(4) = 11
        assert_eq!(body.len(), 6 + 1 + 4);
        assert_eq!(roundtrip(&m), m);
    }

    #[test]
    fn material_nonempty_body_roundtrips() {
        let m = Material {
            class: 10,
            name: "glass".into(),
            body: "shader=refract;alpha=0.5".into(),
            options: OptionSet::new(),
        };
        assert_eq!(roundtrip(&m), m);
    }
}
