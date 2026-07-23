//! `Vis::Channel<T, Tag>` — a vertex/index array. `ChannelBase` (name + owning `Piece` ref) plus a
//! flat `Vec<T>`. 7 instantiations (RECON §4); the Tag is compile-time policy and does not affect
//! the wire layout — only `sizeof(T)` (2/4/8/12) does. Wire: base, then `[u32 count][count × T]`.

use crate::algebra::{Point2, Point3, Vector3};
use std::any::Any;
use storage::class_info::ClassId;
use storage::persistent::Persistent;
use storage::slot::{ReadSlot, Ref, WriteSlot};

/// The abstract base every `Channel<T>` shares (`[Vis.ChannelBase]`): name + owning `Piece` ref.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelBase {
    pub name: String,
    pub piece_ref: Ref,
}

impl ChannelBase {
    fn from_slot(slot: &mut ReadSlot) -> Self {
        let name = slot.read_string().expect("channel name");
        let piece_ref = slot.read_ref().expect("channel piece_ref");
        ChannelBase { name, piece_ref }
    }
    fn store(&self, slot: &mut WriteSlot) {
        slot.write_string(&self.name);
        slot.write_ref(self.piece_ref);
    }
}

/// The 7 concrete element arrays. `Position3` and `TexCoord3` share `Point3`; `Normal3` is
/// `Vector3`; `TexCoord2` is `Point2`; the scalar channels are `u16`/`u32`/`f32`.
#[derive(Debug, Clone, PartialEq)]
pub enum ChannelData {
    Index16(Vec<u16>),
    UInt(Vec<u32>),
    Float(Vec<f32>),
    TexCoord2(Vec<Point2>),
    TexCoord3(Vec<Point3>),
    Position3(Vec<Point3>),
    Normal3(Vec<Vector3>),
}

/// A full `[Vis.Channel<X>]` object.
#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    pub class: ClassId,
    pub base: ChannelBase,
    pub data: ChannelData,
}

fn read_count(slot: &mut ReadSlot) -> usize {
    slot.read_u32().expect("channel element count") as usize
}
fn read_u16s(slot: &mut ReadSlot, n: usize) -> Vec<u16> {
    (0..n)
        .map(|_| {
            let b = slot.read_bytes(2).expect("u16 element");
            u16::from_le_bytes([b[0], b[1]])
        })
        .collect()
}
fn read_u32s(slot: &mut ReadSlot, n: usize) -> Vec<u32> {
    (0..n)
        .map(|_| {
            let b = slot.read_bytes(4).expect("u32 element");
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        })
        .collect()
}
fn read_f32s(slot: &mut ReadSlot, n: usize) -> Vec<f32> {
    (0..n)
        .map(|_| {
            let b = slot.read_bytes(4).expect("f32 element");
            f32::from_le_bytes([b[0], b[1], b[2], b[3]])
        })
        .collect()
}
fn read_point2s(slot: &mut ReadSlot, n: usize) -> Vec<Point2> {
    (0..n)
        .map(|_| Point2::from_le_bytes(slot.read_bytes(Point2::BYTES).expect("point2 element")))
        .collect()
}
fn read_point3s(slot: &mut ReadSlot, n: usize) -> Vec<Point3> {
    (0..n)
        .map(|_| Point3::from_le_bytes(slot.read_bytes(Point3::BYTES).expect("point3 element")))
        .collect()
}
fn read_vector3s(slot: &mut ReadSlot, n: usize) -> Vec<Vector3> {
    (0..n)
        .map(|_| Vector3::from_le_bytes(slot.read_bytes(Vector3::BYTES).expect("vector3 element")))
        .collect()
}

impl Channel {
    pub fn from_slot_index16(class: ClassId, slot: &mut ReadSlot) -> Self {
        let base = ChannelBase::from_slot(slot);
        let n = read_count(slot);
        Channel {
            class,
            base,
            data: ChannelData::Index16(read_u16s(slot, n)),
        }
    }
    pub fn from_slot_uint(class: ClassId, slot: &mut ReadSlot) -> Self {
        let base = ChannelBase::from_slot(slot);
        let n = read_count(slot);
        Channel {
            class,
            base,
            data: ChannelData::UInt(read_u32s(slot, n)),
        }
    }
    pub fn from_slot_float(class: ClassId, slot: &mut ReadSlot) -> Self {
        let base = ChannelBase::from_slot(slot);
        let n = read_count(slot);
        Channel {
            class,
            base,
            data: ChannelData::Float(read_f32s(slot, n)),
        }
    }
    pub fn from_slot_texcoord2(class: ClassId, slot: &mut ReadSlot) -> Self {
        let base = ChannelBase::from_slot(slot);
        let n = read_count(slot);
        Channel {
            class,
            base,
            data: ChannelData::TexCoord2(read_point2s(slot, n)),
        }
    }
    pub fn from_slot_texcoord3(class: ClassId, slot: &mut ReadSlot) -> Self {
        let base = ChannelBase::from_slot(slot);
        let n = read_count(slot);
        Channel {
            class,
            base,
            data: ChannelData::TexCoord3(read_point3s(slot, n)),
        }
    }
    pub fn from_slot_position3(class: ClassId, slot: &mut ReadSlot) -> Self {
        let base = ChannelBase::from_slot(slot);
        let n = read_count(slot);
        Channel {
            class,
            base,
            data: ChannelData::Position3(read_point3s(slot, n)),
        }
    }
    pub fn from_slot_normal3(class: ClassId, slot: &mut ReadSlot) -> Self {
        let base = ChannelBase::from_slot(slot);
        let n = read_count(slot);
        Channel {
            class,
            base,
            data: ChannelData::Normal3(read_vector3s(slot, n)),
        }
    }
}

impl Persistent for Channel {
    fn class(&self) -> ClassId {
        self.class
    }
    fn store(&self, slot: &mut WriteSlot) {
        self.base.store(slot);
        match &self.data {
            ChannelData::Index16(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes());
                }
            }
            ChannelData::UInt(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes());
                }
            }
            ChannelData::Float(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes());
                }
            }
            ChannelData::TexCoord2(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes());
                }
            }
            ChannelData::TexCoord3(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes());
                }
            }
            ChannelData::Position3(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes());
                }
            }
            ChannelData::Normal3(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes());
                }
            }
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(c: &Channel, from_slot: fn(ClassId, &mut ReadSlot) -> Channel) -> Channel {
        let mut w = WriteSlot::new();
        c.store(&mut w);
        let body = w.into_bytes();
        let mut r = ReadSlot::new(&body);
        from_slot(c.class(), &mut r)
    }

    #[test]
    fn index16_channel_roundtrips_with_base() {
        let c = Channel {
            class: 4,
            base: ChannelBase {
                name: "idx".into(),
                piece_ref: Ref(42),
            },
            data: ChannelData::Index16(vec![0, 1, 2, 65535]),
        };
        assert_eq!(roundtrip(&c, Channel::from_slot_index16), c);
    }

    #[test]
    fn position3_and_normal3_roundtrip() {
        let p = Channel {
            class: 6,
            base: ChannelBase {
                name: "pos".into(),
                piece_ref: Ref(7),
            },
            data: ChannelData::Position3(vec![Point3([1.0, 2.0, 3.0]), Point3([4.0, 5.0, 6.0])]),
        };
        assert_eq!(roundtrip(&p, Channel::from_slot_position3), p);
        let n = Channel {
            class: 5,
            base: ChannelBase {
                name: "nrm".into(),
                piece_ref: Ref(7),
            },
            data: ChannelData::Normal3(vec![Vector3([0.0, 1.0, 0.0])]),
        };
        assert_eq!(roundtrip(&n, Channel::from_slot_normal3), n);
    }

    #[test]
    fn the_three_map_absent_element_types_roundtrip() {
        // UInt/Float/TexCoord3 have NO golden data -> synthetic round-trip is their only proof.
        let u = Channel {
            class: 9,
            base: ChannelBase {
                name: "u".into(),
                piece_ref: Ref::NULL,
            },
            data: ChannelData::UInt(vec![1, 2, 0xDEAD_BEEF]),
        };
        assert_eq!(roundtrip(&u, Channel::from_slot_uint), u);
        let f = Channel {
            class: 3,
            base: ChannelBase {
                name: "f".into(),
                piece_ref: Ref::NULL,
            },
            data: ChannelData::Float(vec![1.5, -2.5]),
        };
        assert_eq!(roundtrip(&f, Channel::from_slot_float), f);
        let t = Channel {
            class: 8,
            base: ChannelBase {
                name: "t3".into(),
                piece_ref: Ref::NULL,
            },
            data: ChannelData::TexCoord3(vec![Point3([0.1, 0.2, 0.3])]),
        };
        assert_eq!(roundtrip(&t, Channel::from_slot_texcoord3), t);
    }

    #[test]
    fn texcoord2_roundtrips() {
        let c = Channel {
            class: 7,
            base: ChannelBase {
                name: "uv".into(),
                piece_ref: Ref(1),
            },
            data: ChannelData::TexCoord2(vec![Point2([0.0, 1.0]), Point2([0.5, 0.5])]),
        };
        assert_eq!(roundtrip(&c, Channel::from_slot_texcoord2), c);
    }

    #[test]
    fn empty_channel_is_base_plus_zero_count() {
        let c = Channel {
            class: 4,
            base: ChannelBase {
                name: "e".into(),
                piece_ref: Ref(3),
            },
            data: ChannelData::Index16(vec![]),
        };
        let mut w = WriteSlot::new();
        c.store(&mut w);
        let body = w.into_bytes();
        // "e\0" + ref(4) + count(4) = 2 + 4 + 4 = 10 bytes
        assert_eq!(body.len(), 10);
        assert_eq!(&body[6..10], &[0, 0, 0, 0]);
    }
}
