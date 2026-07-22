use crate::class_info::ClassId;
use crate::persistent::Persistent;
use crate::version::Version;
use mll_core::io::ObinStream;

/// The repository format version we write. Task 1 (recon/FORMAT.md) established that real Storage
/// repos in `.mllev` carry `{major:0, minor:2}` (the `{1,0}` seen at the file start is the OUTER
/// document version written by kdgame, not Storage). The value comes from a single global constant
/// in the DLL, so it is the same for every repository.
pub const REPO_VERSION: Version = Version { major: 0, minor: 2 };

/// The engine's typed object database (`Storage::Repository`). Objects are kept grouped by class
/// (the original uses an RB-tree keyed by `class_info` ordinal; we keep insertion order within a
/// class and group on demand — same observable enumeration for a fixed registration order).
pub struct Repository {
    tag: String,
    objects: Vec<Box<dyn Persistent>>,
}

impl Repository {
    pub fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_string(),
            objects: Vec::new(),
        }
    }
    pub fn tag(&self) -> &str {
        &self.tag
    }
    pub fn len(&self) -> usize {
        self.objects.len()
    }
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
    pub fn add_object(&mut self, obj: Box<dyn Persistent>) {
        self.objects.push(obj);
    }
    pub fn clear(&mut self) {
        self.objects.clear();
    }
    /// All objects (insertion order).
    pub fn all(&self) -> impl Iterator<Item = &dyn Persistent> {
        self.objects.iter().map(|b| b.as_ref())
    }
    /// Objects of exactly `class` (insertion order) — the `getObjects(class_info)` equal_range.
    pub fn get_objects(&self, class: ClassId) -> impl Iterator<Item = &dyn Persistent> {
        self.objects
            .iter()
            .map(|b| b.as_ref())
            .filter(move |o| o.class() == class)
    }

    /// Serialize this repository (`Repository::store`, decompiled @ 0x1000E0F0). `name_of` maps a
    /// `ClassId` to its serialized `class_info::name()` (in the real engine this comes from the
    /// class registry / mutual; here the caller supplies it so `store` stays registry-agnostic).
    pub fn store<'n>(&self, w: &mut ObinStream, name_of: impl Fn(ClassId) -> &'n str) {
        use crate::slot::WriteSlot;

        w.write_cstr(&self.tag);
        REPO_VERSION.store(w);

        // Type table = the distinct classes present, in first-appearance order.
        let mut order: Vec<ClassId> = Vec::new();
        for o in &self.objects {
            if !order.contains(&o.class()) {
                order.push(o.class());
            }
        }
        w.write_u32(order.len() as u32);
        for &cid in &order {
            w.write_cstr(name_of(cid));
        }

        w.write_u32(self.objects.len() as u32);

        // Class-index table, run-length-encoded over the object sequence. `class_index` = position
        // in `order`.
        let index_of = |cid: ClassId| order.iter().position(|&c| c == cid).unwrap() as u32;
        let mut i = 0;
        while i < self.objects.len() {
            let cid = self.objects[i].class();
            let mut run = 1;
            while i + run < self.objects.len() && self.objects[i + run].class() == cid {
                run += 1;
            }
            w.write_u32(index_of(cid));
            w.write_u32(run as u32);
            i += run;
        }

        // Object blobs: each object writes itself; frame as [u32 len][bytes].
        for o in &self.objects {
            let mut slot = WriteSlot::new();
            o.store(&mut slot);
            let body = slot.into_bytes();
            w.write_u32(body.len() as u32);
            w.write_bytes(&body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistent::RawPersistent;

    #[test]
    fn add_and_query_objects_grouped_by_class() {
        let mut repo = Repository::new("test");
        repo.add_object(Box::new(RawPersistent::new(0, vec![1])));
        repo.add_object(Box::new(RawPersistent::new(1, vec![2])));
        repo.add_object(Box::new(RawPersistent::new(0, vec![3])));
        assert_eq!(repo.len(), 3);
        // objects of class 0, in insertion order
        let c0: Vec<_> = repo.get_objects(0).map(|o| o.class()).collect();
        assert_eq!(c0, vec![0, 0]);
        assert_eq!(repo.get_objects(1).count(), 1);
        assert_eq!(repo.get_objects(2).count(), 0);
    }

    #[test]
    fn clear_empties_the_repository() {
        let mut repo = Repository::new("test");
        repo.add_object(Box::new(RawPersistent::new(0, vec![1])));
        repo.clear();
        assert_eq!(repo.len(), 0);
    }

    use mll_core::io::ObinStream;

    #[test]
    fn store_writes_tag_version_typetable_and_object_blobs() {
        let mut repo = Repository::new("map");
        // two class-0 objects then one class-1 object -> type table has classes 0 and 1
        repo.add_object(Box::new(RawPersistent::new(0, vec![0xAA])));
        repo.add_object(Box::new(RawPersistent::new(0, vec![0xBB, 0xBB])));
        repo.add_object(Box::new(RawPersistent::new(1, vec![])));

        let names = ["[A]", "[B]"]; // class_id -> name
        let mut w = ObinStream::new();
        repo.store(&mut w, |cid| names[cid]);

        let mut exp = ObinStream::new();
        exp.write_cstr("map"); // tag
        exp.write_u32(0); // version.major (REPO_VERSION = {0,2})
        exp.write_u32(2); // version.minor
        exp.write_u32(2); // num_classes
        exp.write_cstr("[A]");
        exp.write_cstr("[B]");
        exp.write_u32(3); // num_objects
                          // class-index table (RLE): (class 0, run 2), (class 1, run 1)
        exp.write_u32(0);
        exp.write_u32(2);
        exp.write_u32(1);
        exp.write_u32(1);
        // object blobs: [len][bytes]
        exp.write_u32(1);
        exp.write_bytes(&[0xAA]);
        exp.write_u32(2);
        exp.write_bytes(&[0xBB, 0xBB]);
        exp.write_u32(0); // empty blob

        assert_eq!(w.as_bytes(), exp.as_bytes());
    }

    /// Regression test: `class_index` in the RLE table must be the class's POSITION in the type
    /// table (first-appearance order), not the raw `ClassId`. Sequence is class 5, then class 2,
    /// then class 5 again — so the type table is `[5, 2]` (positions 0 and 1) while the raw
    /// `ClassId`s are 5 and 2. If `store` wrote raw ClassIds instead of type-table positions, this
    /// test would fail (and would also index out of bounds against a 2-entry name table).
    #[test]
    fn store_rle_uses_type_table_position_not_raw_class_id() {
        let mut repo = Repository::new("seq");
        repo.add_object(Box::new(RawPersistent::new(5, vec![0x01])));
        repo.add_object(Box::new(RawPersistent::new(2, vec![0x02, 0x02])));
        repo.add_object(Box::new(RawPersistent::new(5, vec![0x03, 0x03, 0x03])));

        let mut w = ObinStream::new();
        repo.store(&mut w, |cid| match cid {
            5 => "[Five]",
            2 => "[Two]",
            _ => "[?]",
        });

        let mut exp = ObinStream::new();
        exp.write_cstr("seq"); // tag
        exp.write_u32(0); // version.major (REPO_VERSION = {0,2})
        exp.write_u32(2); // version.minor
        exp.write_u32(2); // num_classes
        exp.write_cstr("[Five]"); // type table[0] = class 5 (first appearance)
        exp.write_cstr("[Two]"); // type table[1] = class 2 (second appearance)
        exp.write_u32(3); // num_objects
                          // class-index table (RLE), by TYPE-TABLE POSITION, not raw ClassId:
                          // object0=class5=pos0 run1, object1=class2=pos1 run1, object2=class5=pos0 run1
        exp.write_u32(0);
        exp.write_u32(1);
        exp.write_u32(1);
        exp.write_u32(1);
        exp.write_u32(0);
        exp.write_u32(1);
        // object blobs: [len][bytes]
        exp.write_u32(1);
        exp.write_bytes(&[0x01]);
        exp.write_u32(2);
        exp.write_bytes(&[0x02, 0x02]);
        exp.write_u32(3);
        exp.write_bytes(&[0x03, 0x03, 0x03]);

        assert_eq!(w.as_bytes(), exp.as_bytes());
    }
}
