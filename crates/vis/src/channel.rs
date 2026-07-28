//! `Vis::Channel<T, Tag>` — checked vertex/index array deserialization.

use crate::algebra::{Point2, Point3, Vector3};
use crate::checked_elements;
use std::any::Any;
use storage::class_info::ClassId;
use storage::persistent::Persistent;
use storage::slot::{ReadSlot, Ref, WriteSlot};
use storage::Result;

#[derive(Debug, Clone, PartialEq)]
pub struct ChannelBase {
    pub name: String,
    pub piece_ref: Ref,
}
impl ChannelBase {
    fn from_slot(slot: &mut ReadSlot) -> Result<Self> {
        Ok(Self {
            name: slot.read_string()?,
            piece_ref: slot.read_ref()?,
        })
    }
    fn store(&self, slot: &mut WriteSlot) {
        slot.write_string(&self.name);
        slot.write_ref(self.piece_ref);
    }
}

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
#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    pub class: ClassId,
    pub base: ChannelBase,
    pub data: ChannelData,
}

fn read_count(slot: &mut ReadSlot, bytes: usize) -> Result<usize> {
    let count = slot.read_u32()?;
    checked_elements(
        slot,
        count,
        bytes,
        "channel count exceeds remaining body bytes",
    )
}
fn read_u16s(slot: &mut ReadSlot, n: usize) -> Result<Vec<u16>> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let b = slot.read_bytes(2)?;
        out.push(u16::from_le_bytes([b[0], b[1]]));
    }
    Ok(out)
}
fn read_u32s(slot: &mut ReadSlot, n: usize) -> Result<Vec<u32>> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let b = slot.read_bytes(4)?;
        out.push(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    }
    Ok(out)
}
fn read_f32s(slot: &mut ReadSlot, n: usize) -> Result<Vec<f32>> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let bytes = slot.read_bytes(4)?;
        out.push(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
    }
    Ok(out)
}

fn read_point2s(slot: &mut ReadSlot, n: usize) -> Result<Vec<Point2>> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(Point2::from_le_bytes(slot.read_bytes(Point2::BYTES)?));
    }
    Ok(out)
}
fn read_point3s(slot: &mut ReadSlot, n: usize) -> Result<Vec<Point3>> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(Point3::from_le_bytes(slot.read_bytes(Point3::BYTES)?));
    }
    Ok(out)
}
fn read_vector3s(slot: &mut ReadSlot, n: usize) -> Result<Vec<Vector3>> {
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(Vector3::from_le_bytes(slot.read_bytes(Vector3::BYTES)?));
    }
    Ok(out)
}

impl Channel {
    fn from_slot(
        class: ClassId,
        slot: &mut ReadSlot,
        width: usize,
        data: impl FnOnce(&mut ReadSlot, usize) -> Result<ChannelData>,
    ) -> Result<Self> {
        let base = ChannelBase::from_slot(slot)?;
        let n = read_count(slot, width)?;
        Ok(Self {
            class,
            base,
            data: data(slot, n)?,
        })
    }
    pub fn from_slot_index16(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        Self::from_slot(class, slot, 2, |s, n| {
            Ok(ChannelData::Index16(read_u16s(s, n)?))
        })
    }
    pub fn from_slot_uint(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        Self::from_slot(class, slot, 4, |s, n| {
            Ok(ChannelData::UInt(read_u32s(s, n)?))
        })
    }
    pub fn from_slot_float(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        Self::from_slot(class, slot, 4, |s, n| {
            Ok(ChannelData::Float(read_f32s(s, n)?))
        })
    }
    pub fn from_slot_texcoord2(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        Self::from_slot(class, slot, Point2::BYTES, |s, n| {
            Ok(ChannelData::TexCoord2(read_point2s(s, n)?))
        })
    }
    pub fn from_slot_texcoord3(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        Self::from_slot(class, slot, Point3::BYTES, |s, n| {
            Ok(ChannelData::TexCoord3(read_point3s(s, n)?))
        })
    }
    pub fn from_slot_position3(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        Self::from_slot(class, slot, Point3::BYTES, |s, n| {
            Ok(ChannelData::Position3(read_point3s(s, n)?))
        })
    }
    pub fn from_slot_normal3(class: ClassId, slot: &mut ReadSlot) -> Result<Self> {
        Self::from_slot(class, slot, Vector3::BYTES, |s, n| {
            Ok(ChannelData::Normal3(read_vector3s(s, n)?))
        })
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
                    slot.write_bytes(&x.to_le_bytes())
                }
            }
            ChannelData::UInt(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes())
                }
            }
            ChannelData::Float(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes())
                }
            }
            ChannelData::TexCoord2(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes())
                }
            }
            ChannelData::TexCoord3(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes())
                }
            }
            ChannelData::Position3(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes())
                }
            }
            ChannelData::Normal3(v) => {
                slot.write_u32(v.len() as u32);
                for x in v {
                    slot.write_bytes(&x.to_le_bytes())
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
    fn roundtrip(c: &Channel, f: fn(ClassId, &mut ReadSlot) -> Result<Channel>) -> Channel {
        let mut w = WriteSlot::new();
        c.store(&mut w);
        let body = w.into_bytes();
        f(c.class, &mut ReadSlot::new(&body)).expect("valid channel")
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
        assert_eq!(roundtrip(&c, Channel::from_slot_index16), c)
    }
    #[test]
    fn position3_and_normal3_roundtrip() {
        let p = Channel {
            class: 6,
            base: ChannelBase {
                name: "pos".into(),
                piece_ref: Ref(7),
            },
            data: ChannelData::Position3(vec![Point3([1., 2., 3.]), Point3([4., 5., 6.])]),
        };
        assert_eq!(roundtrip(&p, Channel::from_slot_position3), p);
        let n = Channel {
            class: 5,
            base: ChannelBase {
                name: "nrm".into(),
                piece_ref: Ref(7),
            },
            data: ChannelData::Normal3(vec![Vector3([0., 1., 0.])]),
        };
        assert_eq!(roundtrip(&n, Channel::from_slot_normal3), n)
    }
    #[test]
    fn the_three_map_absent_element_types_roundtrip() {
        let u = Channel {
            class: 9,
            base: ChannelBase {
                name: "u".into(),
                piece_ref: Ref::NULL,
            },
            data: ChannelData::UInt(vec![1, 2, 0xdead_beef]),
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
        assert_eq!(roundtrip(&t, Channel::from_slot_texcoord3), t)
    }
    #[test]
    fn texcoord2_roundtrips() {
        let c = Channel {
            class: 7,
            base: ChannelBase {
                name: "uv".into(),
                piece_ref: Ref(1),
            },
            data: ChannelData::TexCoord2(vec![Point2([0., 1.]), Point2([0.5, 0.5])]),
        };
        assert_eq!(roundtrip(&c, Channel::from_slot_texcoord2), c)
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
        assert_eq!(body.len(), 10);
        assert_eq!(&body[6..10], &[0, 0, 0, 0])
    }
}

#[cfg(test)]
mod hostile_count_tests {
    use super::*;
    use storage::slot::WriteSlot;

    #[test]
    fn oversized_channel_count_returns_err_without_allocating() {
        let mut writer = WriteSlot::new();
        writer.write_string("position");
        writer.write_ref(Ref::NULL);
        writer.write_u32(u32::MAX);
        let body = writer.into_bytes();
        let result =
            std::panic::catch_unwind(|| Channel::from_slot_position3(6, &mut ReadSlot::new(&body)));
        assert!(result.is_ok());
        assert!(result.expect("no panic").is_err());
    }
}
