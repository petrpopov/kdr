//! `Vis::Node` (`[Vis.Node]`) — a transform-hierarchy node. Wire (RECON §5):
//! name, parent_ref, OptionSet, preRotate(64), preTranslate(64), rotation(16), translation(12),
//! postTransform(64). Golden-backed by 3098 Node objects in the 32 `.mllev` maps.

use crate::algebra::{Matrix3, Quaternion, Vector3};
use crate::optionset::OptionSet;
use std::any::Any;
use storage::class_info::ClassId;
use storage::persistent::Persistent;
use storage::slot::{ReadSlot, Ref, WriteSlot};

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub class: ClassId,
    pub name: String,
    pub parent_ref: Ref,
    pub options: OptionSet,
    pub pre_rotate: Matrix3,
    pub pre_translate: Matrix3,
    pub rotation: Quaternion,
    pub translation: Vector3,
    pub post_transform: Matrix3,
}

impl Node {
    pub fn from_slot(class: ClassId, slot: &mut ReadSlot) -> Self {
        let name = slot.read_string().expect("[Vis.Node] name");
        let parent_ref = slot.read_ref().expect("[Vis.Node] parent_ref");
        let options = OptionSet::from_slot(slot);
        let pre_rotate =
            Matrix3::from_le_bytes(slot.read_bytes(Matrix3::BYTES).expect("preRotate"));
        let pre_translate =
            Matrix3::from_le_bytes(slot.read_bytes(Matrix3::BYTES).expect("preTranslate"));
        let rotation =
            Quaternion::from_le_bytes(slot.read_bytes(Quaternion::BYTES).expect("rotation"));
        let translation =
            Vector3::from_le_bytes(slot.read_bytes(Vector3::BYTES).expect("translation"));
        let post_transform =
            Matrix3::from_le_bytes(slot.read_bytes(Matrix3::BYTES).expect("postTransform"));
        Node {
            class,
            name,
            parent_ref,
            options,
            pre_rotate,
            pre_translate,
            rotation,
            translation,
            post_transform,
        }
    }
}

impl Persistent for Node {
    fn class(&self) -> ClassId {
        self.class
    }
    fn store(&self, slot: &mut WriteSlot) {
        slot.write_string(&self.name);
        slot.write_ref(self.parent_ref);
        self.options.store(slot);
        slot.write_bytes(&self.pre_rotate.to_le_bytes());
        slot.write_bytes(&self.pre_translate.to_le_bytes());
        slot.write_bytes(&self.rotation.to_le_bytes());
        slot.write_bytes(&self.translation.to_le_bytes());
        slot.write_bytes(&self.post_transform.to_le_bytes());
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optionset::OptionValue;

    fn sample() -> Node {
        Node {
            class: 11,
            name: "DynObj".into(),
            parent_ref: Ref::NULL,
            options: OptionSet::new(),
            pre_rotate: Matrix3(std::array::from_fn(|i| i as f32)),
            pre_translate: Matrix3(std::array::from_fn(|i| i as f32 + 16.0)),
            rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
            translation: Vector3([1.0, 2.0, 3.0]),
            post_transform: Matrix3(std::array::from_fn(|i| i as f32 + 32.0)),
        }
    }

    fn roundtrip(n: &Node) -> (Node, Vec<u8>) {
        let mut w = WriteSlot::new();
        n.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        (Node::from_slot(n.class(), &mut r), body)
    }

    #[test]
    fn node_with_empty_optionset_roundtrips_and_is_235_shaped() {
        let n = sample();
        let (back, body) = roundtrip(&n);
        assert_eq!(back, n);
        // "DynObj\0"(7) + ref(4) + OptionSet count(4) + transforms(220) = 235
        assert_eq!(body.len(), 7 + 4 + 4 + 220);
    }

    #[test]
    fn node_with_populated_optionset_roundtrips() {
        let mut n = sample();
        n.options = OptionSet {
            entries: vec![("tint".into(), OptionValue::Vec3(Vector3([1.0, 0.0, 0.0])))],
        };
        let (back, body1) = roundtrip(&n);
        assert_eq!(back, n);
        let mut w = WriteSlot::new();
        back.store(&mut w);
        assert_eq!(w.into_bytes(), body1); // restore->store byte-identical
    }
}
