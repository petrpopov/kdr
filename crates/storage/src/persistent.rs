use crate::class_info::ClassId;
use crate::error::Result;
use crate::slot::{ReadSlot, WriteSlot};
use std::any::Any;

/// A fallible factory that reconstructs an object of `class` from a bounded `ReadSlot`.
pub type Factory = fn(class: ClassId, slot: &mut ReadSlot) -> Result<Box<dyn Persistent>>;

/// The contract every serializable object honors (`Storage::PersistentBase`): it knows its class
/// and can write its own fields. Reconstruction is fallible via a `Factory` registered in `Registry`.
pub trait Persistent: Any {
    fn class(&self) -> ClassId;
    /// Write this object's fields (the base `PersistentBase::store` is empty — a bare object writes
    /// nothing; overrides emit their fields).
    fn store(&self, slot: &mut WriteSlot);
    fn as_any(&self) -> &dyn Any;
}

/// An object whose class isn't (yet) modeled in Rust — its body is kept as opaque bytes so real
/// data (e.g. `[Vis.*]` objects, defined in the not-yet-ported `vis`) round-trips byte-exactly.
pub struct RawPersistent {
    class: ClassId,
    pub body: Vec<u8>,
}

impl RawPersistent {
    pub fn new(class: ClassId, body: Vec<u8>) -> Self {
        Self { class, body }
    }
    /// Factory: consume the whole blob as the opaque body.
    pub fn from_slot(class: ClassId, slot: &mut ReadSlot) -> Self {
        Self {
            class,
            body: slot.rest().to_vec(),
        }
    }
}

impl Persistent for RawPersistent {
    fn class(&self) -> ClassId {
        self.class
    }
    fn store(&self, slot: &mut WriteSlot) {
        slot.write_bytes(&self.body);
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
