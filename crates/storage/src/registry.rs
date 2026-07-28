use crate::class_info::{ClassId, ClassInfo};
use crate::error::Result;
use crate::persistent::{Factory, Persistent};
use crate::slot::ReadSlot;
use std::collections::HashMap;

/// The class registry — port of `Storage::Registry` + `mutual::rtti_service`.
/// An owned value (not a global singleton) — idiomatic and testable, matching how
/// `mll_fs::system` became an owned value.
#[derive(Default)]
pub struct Registry {
    classes: Vec<ClassInfo>,
    factories: Vec<Factory>,
    by_name: HashMap<String, ClassId>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a class; returns its `ClassId` (= registration ordinal).
    pub fn register(&mut self, name: &str, parent: Option<ClassId>, factory: Factory) -> ClassId {
        let level = parent.map_or(0, |p| self.classes[p].level + 1);
        let id = self.classes.len();
        self.classes.push(ClassInfo {
            name: name.to_string(),
            parent,
            level,
        });
        self.factories.push(factory);
        self.by_name.insert(name.to_string(), id);
        id
    }

    pub fn class_by_name(&self, name: &str) -> Option<ClassId> {
        self.by_name.get(name).copied()
    }

    pub fn info(&self, id: ClassId) -> &ClassInfo {
        &self.classes[id]
    }

    pub fn len(&self) -> usize {
        self.classes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.classes.is_empty()
    }

    /// True iff `child` is `ancestor` or transitively derives from it (parent-chain walk =
    /// `mutual::slice`'s subclass inclusion).
    pub fn is_a(&self, child: ClassId, ancestor: ClassId) -> bool {
        let mut cur = Some(child);
        while let Some(c) = cur {
            if c == ancestor {
                return true;
            }
            cur = self.classes[c].parent;
        }
        false
    }

    /// Fallibly construct a new object of `class` from its bounded body slot.
    pub fn make(&self, class: ClassId, slot: &mut ReadSlot) -> Result<Box<dyn Persistent>> {
        (self.factories[class])(class, slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistent::RawPersistent;

    fn raw_factory() -> Factory {
        |class, slot| Ok(Box::new(RawPersistent::from_slot(class, slot)))
    }

    #[test]
    fn register_assigns_incrementing_ids_and_resolves_by_name() {
        let mut reg = Registry::new();
        let node = reg.register("[Vis.Node]", None, raw_factory());
        let shape = reg.register("[Vis.Shape]", Some(node), raw_factory());
        assert_eq!(node, 0);
        assert_eq!(shape, 1);
        assert_eq!(reg.class_by_name("[Vis.Shape]"), Some(shape));
        assert_eq!(reg.class_by_name("[Nope]"), None);
        assert_eq!(reg.info(shape).level, 1);
        assert_eq!(reg.info(node).level, 0);
    }

    #[test]
    fn is_a_walks_the_parent_chain() {
        let mut reg = Registry::new();
        let base = reg.register("[Vis.Node]", None, raw_factory());
        let mid = reg.register("[Vis.Shape]", Some(base), raw_factory());
        let leaf = reg.register("[Vis.Mesh]", Some(mid), raw_factory());
        assert!(reg.is_a(leaf, base));
        assert!(reg.is_a(leaf, leaf));
        assert!(!reg.is_a(base, leaf));
    }
}
