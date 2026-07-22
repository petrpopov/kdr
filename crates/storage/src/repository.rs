use crate::class_info::ClassId;
use crate::persistent::Persistent;
use crate::version::Version;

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
}
