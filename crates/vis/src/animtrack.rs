//! `Vis::AnimTrack` (`[Vis.AnimTrack]`) — per-node keyframe animation (origin + orient). Wire
//! (RECON §5, confirmed by decompiling `AnimTrack::store`): `{u32 major, u32 minor}` header,
//! node_name(str), originAnim `[u32 n] + n×{u32 time, Point3}`, orientAnim `[u32 n] + n×{u32 time,
//! Quaternion}`. Version = {0, 1} (vis.dll globals 0x10025050=0 / 0x10025054=1). Map-absent ->
//! synthetic round-trip only (KNOWN_DIVERGENCES).

use crate::algebra::{Point3, Quaternion};
use std::any::Any;
use storage::class_info::ClassId;
use storage::persistent::Persistent;
use storage::slot::{ReadSlot, WriteSlot};

/// Version header the writer emits, from vis.dll globals `dword_10025050` / `dword_10025054`.
pub const VERSION_MAJOR: u32 = 0;
pub const VERSION_MINOR: u32 = 1;

/// One keyframe: a `u32` time and a value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key<T> {
    pub time: u32,
    pub value: T,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimTrack {
    pub class: ClassId,
    pub node_name: String,
    pub origin_anim: Vec<Key<Point3>>,
    pub orient_anim: Vec<Key<Quaternion>>,
}

impl AnimTrack {
    pub fn from_slot(class: ClassId, slot: &mut ReadSlot) -> Self {
        let major = slot.read_u32().expect("animtrack version major");
        let minor = slot.read_u32().expect("animtrack version minor");
        // The original throws AnimError on mismatch; real tracks are always {0,1}. We re-emit the
        // constant on store, so we only accept the known version for well-formed data.
        assert_eq!(
            (major, minor),
            (VERSION_MAJOR, VERSION_MINOR),
            "unexpected AnimTrack version {major}.{minor}"
        );
        let node_name = slot.read_string().expect("animtrack node_name");

        let n_origin = slot.read_u32().expect("originAnim nkeys") as usize;
        let mut origin_anim = Vec::with_capacity(n_origin);
        for _ in 0..n_origin {
            let time = slot.read_u32().expect("origin key time");
            let value =
                Point3::from_le_bytes(slot.read_bytes(Point3::BYTES).expect("origin key value"));
            origin_anim.push(Key { time, value });
        }

        let n_orient = slot.read_u32().expect("orientAnim nkeys") as usize;
        let mut orient_anim = Vec::with_capacity(n_orient);
        for _ in 0..n_orient {
            let time = slot.read_u32().expect("orient key time");
            let value = Quaternion::from_le_bytes(
                slot.read_bytes(Quaternion::BYTES)
                    .expect("orient key value"),
            );
            orient_anim.push(Key { time, value });
        }

        AnimTrack {
            class,
            node_name,
            origin_anim,
            orient_anim,
        }
    }
}

impl Persistent for AnimTrack {
    fn class(&self) -> ClassId {
        self.class
    }
    fn store(&self, slot: &mut WriteSlot) {
        slot.write_u32(VERSION_MAJOR);
        slot.write_u32(VERSION_MINOR);
        slot.write_string(&self.node_name);

        slot.write_u32(self.origin_anim.len() as u32);
        for k in &self.origin_anim {
            slot.write_u32(k.time);
            slot.write_bytes(&k.value.to_le_bytes());
        }

        slot.write_u32(self.orient_anim.len() as u32);
        for k in &self.orient_anim {
            slot.write_u32(k.time);
            slot.write_bytes(&k.value.to_le_bytes());
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animtrack_roundtrips_both_animations() {
        let a = AnimTrack {
            class: 2,
            node_name: "Bone01".into(),
            origin_anim: vec![
                Key {
                    time: 0,
                    value: Point3([0.0, 0.0, 0.0]),
                },
                Key {
                    time: 100,
                    value: Point3([1.0, 2.0, 3.0]),
                },
            ],
            orient_anim: vec![Key {
                time: 50,
                value: Quaternion([0.0, 0.0, 0.0, 1.0]),
            }],
        };
        let mut w = WriteSlot::new();
        a.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        assert_eq!(AnimTrack::from_slot(a.class(), &mut r), a);
        // header {0,1}(8) + "Bone01\0"(7) + [n=2](4) + 2*(time 4 + point3 12) + [n=1](4) + 1*(4+16)
        assert_eq!(body.len(), 8 + 7 + 4 + 2 * 16 + 4 + 20);
        assert_eq!(&body[0..8], &[0, 0, 0, 0, 1, 0, 0, 0]); // version {0,1}
    }

    #[test]
    fn empty_animtrack_is_header_plus_name_plus_two_zero_counts() {
        let a = AnimTrack {
            class: 2,
            node_name: "n".into(),
            origin_anim: vec![],
            orient_anim: vec![],
        };
        let mut w = WriteSlot::new();
        a.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        assert_eq!(AnimTrack::from_slot(a.class(), &mut r), a);
        assert_eq!(body.len(), 8 + 2 + 4 + 4); // header + "n\0" + two u32 counts
    }
}
