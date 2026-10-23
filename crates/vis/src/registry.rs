//! `register_all` — wire the `[Vis.*]` classes into a `storage::Registry` with TYPED factories
//! (replacing Storage's opaque `RawPersistent`). Registration order is load-bearing: the 13
//! concrete classes are registered in ascending-tag order so `Repository::store` (type table sorted
//! by ClassId) reproduces every `.mllev` map's type table byte-exact (verified across 3098 repos).

use crate::animtrack::AnimTrack;
use crate::channel::Channel;
use crate::material::Material;
use crate::node::Node;
use crate::particles::Particles;
use crate::polygroup::PolyGroup;
use crate::shape::Shape;
use storage::persistent::RawPersistent;
use storage::registry::Registry;

/// Register the 2 abstract bases + 13 concrete `[Vis.*]` classes into `reg`.
pub fn register_all(reg: &mut Registry) {
    // Abstract bases first (parents of the concretes; carry no PersistentClassImpl in the original
    // and never appear in a repository type table). Their RawPersistent factory is never invoked.
    let channel_base = reg.register("[Vis.ChannelBase]", None, |c, s| {
        Ok(Box::new(RawPersistent::from_slot(c, s)))
    });
    let piece = reg.register("[Vis.Piece]", None, |c, s| {
        Ok(Box::new(RawPersistent::from_slot(c, s)))
    });

    // The 13 concrete classes, ASCENDING TAG (alphabetical) order — see module doc.
    reg.register("[Vis.AnimTrack]", None, |c, s| {
        Ok(Box::new(AnimTrack::from_slot(c, s)?))
    });
    reg.register("[Vis.Channel<Float>]", Some(channel_base), |c, s| {
        Ok(Box::new(Channel::from_slot_float(c, s)?))
    });
    reg.register("[Vis.Channel<Index16>]", Some(channel_base), |c, s| {
        Ok(Box::new(Channel::from_slot_index16(c, s)?))
    });
    reg.register("[Vis.Channel<Normal3>]", Some(channel_base), |c, s| {
        Ok(Box::new(Channel::from_slot_normal3(c, s)?))
    });
    reg.register("[Vis.Channel<Position3>]", Some(channel_base), |c, s| {
        Ok(Box::new(Channel::from_slot_position3(c, s)?))
    });
    reg.register("[Vis.Channel<TexCoord2>]", Some(channel_base), |c, s| {
        Ok(Box::new(Channel::from_slot_texcoord2(c, s)?))
    });
    reg.register("[Vis.Channel<TexCoord3>]", Some(channel_base), |c, s| {
        Ok(Box::new(Channel::from_slot_texcoord3(c, s)?))
    });
    reg.register("[Vis.Channel<UInt>]", Some(channel_base), |c, s| {
        Ok(Box::new(Channel::from_slot_uint(c, s)?))
    });
    reg.register("[Vis.Material]", None, |c, s| {
        Ok(Box::new(Material::from_slot(c, s)?))
    });
    reg.register("[Vis.Node]", None, |c, s| {
        Ok(Box::new(Node::from_slot(c, s)?))
    });
    reg.register("[Vis.Particles]", Some(piece), |c, s| {
        Ok(Box::new(Particles::from_slot(c, s)?))
    });
    reg.register("[Vis.PolyGroup]", None, |c, s| {
        Ok(Box::new(PolyGroup::from_slot(c, s)?))
    });
    reg.register("[Vis.Shape]", Some(piece), |c, s| {
        Ok(Box::new(Shape::from_slot(c, s)?))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_vis_class_is_registered_under_its_parent() {
        let mut reg = Registry::new();
        register_all(&mut reg);
        let id = |name: &str| {
            reg.class_by_name(name)
                .unwrap_or_else(|| panic!("{name} не зарегистрирован"))
        };
        let cb = id("[Vis.ChannelBase]");
        let piece = id("[Vis.Piece]");
        for name in [
            "[Vis.Channel<Float>]",
            "[Vis.Channel<Index16>]",
            "[Vis.Channel<Normal3>]",
            "[Vis.Channel<Position3>]",
            "[Vis.Channel<TexCoord2>]",
            "[Vis.Channel<TexCoord3>]",
            "[Vis.Channel<UInt>]",
        ] {
            assert!(reg.is_a(id(name), cb), "{name} : ChannelBase");
            assert!(!reg.is_a(id(name), piece), "{name} не Piece");
        }
        for name in ["[Vis.Shape]", "[Vis.Particles]"] {
            assert!(reg.is_a(id(name), piece), "{name} : Piece");
            assert!(!reg.is_a(id(name), cb), "{name} не ChannelBase");
        }
        for name in [
            "[Vis.AnimTrack]",
            "[Vis.Material]",
            "[Vis.Node]",
            "[Vis.PolyGroup]",
        ] {
            assert!(
                !reg.is_a(id(name), cb) && !reg.is_a(id(name), piece),
                "{name} без родителя"
            );
        }
    }

    #[test]
    fn map_class_ids_sort_into_the_shipped_type_table_order() {
        // The 7 map classes, sorted by ClassId, must equal the order every .mllev repo uses.
        let mut reg = Registry::new();
        register_all(&mut reg);
        let map_tags = [
            "[Vis.Channel<Index16>]",
            "[Vis.Channel<Normal3>]",
            "[Vis.Channel<Position3>]",
            "[Vis.Channel<TexCoord2>]",
            "[Vis.Material]",
            "[Vis.Node]",
            "[Vis.Shape]",
        ];
        let mut ids: Vec<usize> = map_tags
            .iter()
            .map(|t| reg.class_by_name(t).unwrap())
            .collect();
        ids.sort_unstable();
        let sorted_names: Vec<&str> = ids.iter().map(|&id| reg.info(id).name.as_str()).collect();
        assert_eq!(sorted_names, map_tags);
    }
}

#[cfg(test)]
mod malformed_typed_body_tests {
    use super::*;
    use mll_core::io::{IbinStream, ObinStream};
    use storage::Repository;

    #[test]
    fn typed_factory_rejects_empty_node_body_without_panicking() {
        let mut registry = Registry::new();
        register_all(&mut registry);
        let mut bytes = ObinStream::new();
        bytes.write_cstr("MASCEV04");
        bytes.write_u32(0);
        bytes.write_u32(2);
        bytes.write_u32(1);
        bytes.write_cstr("[Vis.Node]");
        bytes.write_u32(1);
        bytes.write_u32(0);
        bytes.write_u32(1);
        bytes.write_u32(0); // valid repository framing, malformed typed body
        let result = std::panic::catch_unwind(|| {
            let mut input = IbinStream::new(bytes.as_bytes());
            Repository::restore(&mut input, "MASCEV04", &registry)
        });
        assert!(result.is_ok(), "typed body must not panic");
        assert!(result.expect("no panic").is_err());
    }
}
