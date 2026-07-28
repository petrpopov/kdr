use crate::class_info::ClassId;
use crate::error::{Result, StorageError};
use crate::persistent::Persistent;
use crate::registry::Registry;
use crate::version::Version;
use mll_core::io::{IbinStream, ObinStream};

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

        // Type table = the distinct classes present, in CLASS-ORDINAL order (ascending ClassId).
        // The engine writes it from an RB-set of class_info sorted by registration ordinal; real
        // `.mllev` maps confirm a fixed (non-first-appearance) order — see recon/FORMAT.md. Our
        // `ClassId` IS the registration ordinal, so sorting by it reproduces that order.
        let mut order: Vec<ClassId> = Vec::new();
        for o in &self.objects {
            if !order.contains(&o.class()) {
                order.push(o.class());
            }
        }
        order.sort_unstable();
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

    /// Deserialize a repository (`Repository::restore`, decompiled @ 0x1000DB00). `own_tag` is the
    /// tag this repository expects; `reg` resolves class names to factories.
    pub fn restore(r: &mut IbinStream, own_tag: &str, reg: &Registry) -> Result<Self> {
        use crate::slot::ReadSlot;

        let tag = r.read_cstr()?;
        if tag != own_tag {
            return Err(StorageError::WrongTag {
                expected: own_tag.to_string(),
                got: tag,
            });
        }
        let version = Version::restore(r)?;
        if version.major != REPO_VERSION.major {
            return Err(StorageError::WrongVersion {
                expected: REPO_VERSION.major,
                got: version.major,
            });
        }

        let num_classes = r.read_u32()? as usize;
        if num_classes > r.remaining() {
            return Err(StorageError::Malformed(
                "class count cannot fit NUL-terminated names",
            ));
        }
        let mut table: Vec<ClassId> = Vec::new();
        for _ in 0..num_classes {
            let name = r.read_cstr()?;
            let cid = reg
                .class_by_name(&name)
                .ok_or(StorageError::UnknownClass(name))?;
            table.push(cid);
        }

        let num_objects = r.read_u32()? as usize;
        if num_objects > r.remaining() / 4 {
            return Err(StorageError::Malformed(
                "object count cannot fit blob length fields",
            ));
        }
        let mut per_object_class: Vec<ClassId> = Vec::new();
        while per_object_class.len() < num_objects {
            let idx = r.read_u32()? as usize;
            let run = r.read_u32()? as usize;
            let class = *table.get(idx).ok_or(StorageError::Malformed(
                "RLE class index outside type table",
            ))?;
            if run == 0 {
                return Err(StorageError::Malformed("RLE run is zero"));
            }
            let end = per_object_class
                .len()
                .checked_add(run)
                .ok_or(StorageError::Malformed("RLE run count overflows"))?;
            if end > num_objects {
                return Err(StorageError::Malformed("RLE runs exceed object count"));
            }
            per_object_class.resize(end, class);
        }

        let mut repo = Repository::new(own_tag);
        for cid in per_object_class {
            let len = r.read_u32()? as usize;
            let blob = r.read_bytes(len)?;
            let mut slot = ReadSlot::new(blob);
            let object = reg.make(cid, &mut slot)?;
            if slot.remaining() != 0 {
                return Err(StorageError::Malformed(
                    "typed object has trailing body bytes",
                ));
            }
            repo.add_object(object);
        }
        Ok(repo)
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

    /// Regression test: the type table is written in CLASS-ORDINAL order (ascending `ClassId`),
    /// not first-appearance order, and `class_index` in the RLE table is the class's POSITION in
    /// that ordinal-sorted table. Sequence is class 5, then class 2, then class 5 again — first
    /// appearance would give table `[5, 2]`, but the ordinal-sorted table is `[2, 5]` (class 2 at
    /// position 0, class 5 at position 1). If `store` used first-appearance order instead of
    /// ClassId order, this test would fail.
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
        exp.write_cstr("[Two]"); // type table[0] = class 2 (ordinal order: ClassId 2 < 5)
        exp.write_cstr("[Five]"); // type table[1] = class 5
        exp.write_u32(3); // num_objects
                          // class-index table (RLE), by TYPE-TABLE POSITION, not raw ClassId:
                          // object0=class5=pos1 run1, object1=class2=pos0 run1, object2=class5=pos1 run1
        exp.write_u32(1);
        exp.write_u32(1);
        exp.write_u32(0);
        exp.write_u32(1);
        exp.write_u32(1);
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

    use crate::error::StorageError;
    use crate::registry::Registry;
    use mll_core::io::IbinStream;

    fn two_class_registry() -> Registry {
        let mut reg = Registry::new();
        reg.register("[A]", None, |c, s| {
            Ok(Box::new(RawPersistent::from_slot(c, s)))
        });
        reg.register("[B]", None, |c, s| {
            Ok(Box::new(RawPersistent::from_slot(c, s)))
        });
        reg
    }

    #[test]
    fn store_then_restore_reproduces_objects() {
        let reg = two_class_registry();
        let mut repo = Repository::new("map");
        repo.add_object(Box::new(RawPersistent::new(0, vec![0xAA])));
        repo.add_object(Box::new(RawPersistent::new(0, vec![0xBB, 0xBB])));
        repo.add_object(Box::new(RawPersistent::new(1, vec![])));

        let mut w = ObinStream::new();
        repo.store(&mut w, |cid| reg.info(cid).name.as_str());
        let bytes = w.into_bytes();

        let mut r = IbinStream::new(&bytes);
        let restored = Repository::restore(&mut r, "map", &reg).unwrap();
        assert_eq!(restored.len(), 3);
        let bodies: Vec<Vec<u8>> = restored
            .all()
            .map(|o| {
                o.as_any()
                    .downcast_ref::<RawPersistent>()
                    .unwrap()
                    .body
                    .clone()
            })
            .collect();
        assert_eq!(bodies, vec![vec![0xAA], vec![0xBB, 0xBB], vec![]]);

        // Re-serialize -> byte-identical (the strongest round-trip check).
        let mut w2 = ObinStream::new();
        restored.store(&mut w2, |cid| reg.info(cid).name.as_str());
        assert_eq!(w2.as_bytes(), bytes.as_slice());
    }

    #[test]
    fn empty_repository_roundtrips() {
        // An empty repo serializes to exactly [tag][version][0 classes][0 objects] and reads back
        // clean (the RLE loop never runs, no object blobs) — the base case of the format.
        let reg = two_class_registry();
        let repo = Repository::new("map");

        let mut w = ObinStream::new();
        repo.store(&mut w, |cid| reg.info(cid).name.as_str());
        let bytes = w.into_bytes();

        let mut exp = ObinStream::new();
        exp.write_cstr("map");
        exp.write_u32(0); // version.major
        exp.write_u32(2); // version.minor
        exp.write_u32(0); // num_classes
        exp.write_u32(0); // num_objects
        assert_eq!(bytes.as_slice(), exp.as_bytes());

        let mut r = IbinStream::new(&bytes);
        let restored = Repository::restore(&mut r, "map", &reg).unwrap();
        assert_eq!(restored.len(), 0);
        assert_eq!(r.tell(), bytes.len()); // consumed exactly the repo, nothing left over
    }

    #[test]
    fn restore_rejects_wrong_tag() {
        let reg = two_class_registry();
        let repo = Repository::new("mapA");
        let mut w = ObinStream::new();
        repo.store(&mut w, |cid| reg.info(cid).name.as_str());
        let mut r = IbinStream::new(w.as_bytes());
        // `Repository` doesn't (and shouldn't) implement PartialEq/Debug (it holds
        // `Vec<Box<dyn Persistent>>`), so `unwrap_err()`/assert_eq! on the whole Result won't
        // compile either (both require `T: Debug`) — match out the error explicitly instead.
        match Repository::restore(&mut r, "mapB", &reg) {
            Err(e) => assert_eq!(
                e,
                StorageError::WrongTag {
                    expected: "mapB".into(),
                    got: "mapA".into()
                }
            ),
            Ok(_) => panic!("expected WrongTag error"),
        }
    }

    #[test]
    fn restore_rejects_unknown_class() {
        let reg = two_class_registry();
        let mut repo = Repository::new("map");
        repo.add_object(Box::new(RawPersistent::new(0, vec![])));
        let mut w = ObinStream::new();
        repo.store(&mut w, |_| "[UNREGISTERED]");
        let mut r = IbinStream::new(w.as_bytes());
        match Repository::restore(&mut r, "map", &reg) {
            Err(e) => assert_eq!(e, StorageError::UnknownClass("[UNREGISTERED]".into())),
            Ok(_) => panic!("expected UnknownClass error"),
        }
    }

    #[test]
    fn restore_rejects_wrong_version() {
        let reg = two_class_registry();
        // Hand-crafted stream: `store` always writes REPO_VERSION = {0,2}, so the only way to
        // exercise the WrongVersion path is to build a minimal stream by hand with a bad major.
        let mut w = ObinStream::new();
        w.write_cstr("map"); // tag
        w.write_u32(9); // version.major (wrong; REPO_VERSION.major == 0)
        w.write_u32(0); // version.minor
        w.write_u32(0); // num_classes
        w.write_u32(0); // num_objects
        let mut r = IbinStream::new(w.as_bytes());
        match Repository::restore(&mut r, "map", &reg) {
            Err(e) => assert_eq!(
                e,
                StorageError::WrongVersion {
                    expected: 0,
                    got: 9
                }
            ),
            Ok(_) => panic!("expected WrongVersion error"),
        }
    }
}

#[cfg(test)]
mod hostile_restore_tests {
    use super::*;
    use crate::persistent::RawPersistent;
    use crate::registry::Registry;
    use mll_core::io::ObinStream;

    #[test]
    fn restore_rejects_invalid_rle_index_without_panicking() {
        let mut registry = Registry::new();
        registry.register("[Raw]", None, |class, slot| {
            Ok(Box::new(RawPersistent::from_slot(class, slot)))
        });
        let mut bytes = ObinStream::new();
        bytes.write_cstr("repo");
        bytes.write_u32(0);
        bytes.write_u32(2);
        bytes.write_u32(1);
        bytes.write_cstr("[Raw]");
        bytes.write_u32(1);
        bytes.write_u32(1); // outside one-entry table
        bytes.write_u32(1);
        bytes.write_u32(0);
        let result = std::panic::catch_unwind(|| {
            let mut input = IbinStream::new(bytes.as_bytes());
            Repository::restore(&mut input, "repo", &registry)
        });
        assert!(result.is_ok(), "malformed RLE must not panic");
        assert!(result.expect("no panic").is_err());
    }
}
