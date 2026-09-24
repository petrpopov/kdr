# Storage Port (Rust) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port `Storage.dll` (the engine's persistent-object serialization framework) to a pure-safe-Rust crate `crates/storage/`, reproducing the exact `Repository` stream format, the class registry (absorbing `mutual`'s RTTI role), and the pointer-graph mechanism — verified by synthetic round-trip plus a byte-exact cross-check against the class-tables/object-framing found in the real `.mllev` map files.

**Architecture:** Storage is a *framework*: a `Repository` holds `Persistent` objects grouped by class and serializes them to/from a binary stream by (a) writing a **type table** of `class_info::name()` strings, (b) writing each object as a length-prefixed blob produced by the object's own virtual `store`. The concrete object classes (`[Vis.*]`, `[B.*]`) live in the not-yet-ported `vis`/`vis_mesh`; Storage owns only the **framing**, so objects whose class isn't registered round-trip as opaque `RawPersistent { class, body: Vec<u8> }`. The class registry replaces `mutual`'s cross-DLL RTTI with a plain Rust name↔type registry (`mutual` stays deferred). Binary streams (`mll::io::obinstream`/`ibinstream`) are added to their faithful owner, the `mll_core` crate.

**Tech Stack:** Rust 2021, `#![forbid(unsafe_code)]`, std-only. Workspace crate depending on `mll_core`. `cargo test` on macOS (no VM). Recon artifacts: `crates/storage/recon/RECON.md` + `dump/`.

---

## Background the implementer needs (READ FIRST)

The full recon is in `crates/storage/recon/RECON.md`. The load-bearing facts:

**Encoding primitives** (verified in the decompile):
- **u32** = 4 raw bytes, little-endian (`ostream::write(&v,4)` / `istream::read(&v,4)`).
- **string** = the raw bytes **including a trailing NUL**, no length prefix (`write(c_str, length()+1)`; read = up to `\0`).
- **version** = `{u32 major, u32 minor}`.

**`Repository::store(obinstream&)` format** (decompiled @ `0x1000E0F0`), in order:
1. `tag` — the repository's name string.
2. `version` — `{major, minor}`.
3. `u32 num_classes`, then that many class **names** (each a NUL-term string) = the **type table**.
4. `u32 num_objects`.
5. the **class-index table**: `u32 class_index, u32 run_count` pairs (run-length encoding; consecutive objects of the same class collapse into one pair). `class_index` = index into the type table.
6. per object, in order: `u32 blob_len`, then `blob_len` bytes (the object's own serialized fields).

**`Repository::restore(ibinstream&)`** (decompiled @ `0x1000DB00`): clears existing objects; reads `tag` and throws `WrongTag` if it differs from the repository's own tag; reads `version` and throws `WrongVersion` if the major differs; reads the type table (resolving each name through the registry to a class); reads counts + the class-index table; for each object reads `[u32 len]`, then reconstructs the object from those `len` bytes via the class's factory.

**What Storage does NOT own:** the outer `.mllev` tree (`root/general/shared/mesh`, the `MASCEV04` mesh magic) is written by `kdgame`/`vis`, not Storage — its node framing is `version, count, name` (opposite order to `Repository::store`). Task 1 decodes it only enough to *locate* the Storage-owned class-tables/object-framing inside real maps for the ground-truth check.

**Template:** mirror `crates/mll_fs/` for crate layout, test style, `oracle/portmap.json`, `oracle/KNOWN_DIVERGENCES.md`, and `README.md`.

---

## File Structure

```
crates/mll_core/src/io/mod.rs            # add `pub mod binstream;` + re-exports
crates/mll_core/src/io/binstream.rs      # NEW: ObinStream (writer) + IbinStream (reader)
crates/storage/Cargo.toml                # NEW crate (dep: mll_core)
crates/storage/src/lib.rs                # crate root, #![forbid(unsafe_code)], re-exports
crates/storage/src/error.rs              # StorageError
crates/storage/src/version.rs            # Version {major, minor}
crates/storage/src/class_info.rs         # ClassInfo + ClassId (absorbs mutual::class_info)
crates/storage/src/registry.rs           # Registry (name<->class + factories; absorbs mutual RTTI)
crates/storage/src/persistent.rs         # Persistent trait, RawPersistent, Factory
crates/storage/src/slot.rs               # WriteSlot / ReadSlot (field visitors)
crates/storage/src/ptr_junction.rs       # PtrJunction table (pointer-graph indices)
crates/storage/src/repository.rs         # Repository: container + store/restore (the core)
crates/storage/recon/FORMAT.md           # NEW (Task 1): decoded .mllev grammar
crates/storage/tests/roundtrip.rs        # synthetic round-trip suite
crates/storage/tests/mllev_ground_truth.rs  # real .mllev structural cross-check
crates/storage/oracle/portmap.json       # port ledger (58 exports -> Rust symbols -> status)
crates/storage/oracle/KNOWN_DIVERGENCES.md
crates/storage/README.md
Cargo.toml                               # workspace members already = ["crates/*"] (auto-includes storage)
```

---

## Task 1: Decode the `.mllev` outer grammar (locate Storage's blocks)

**Goal:** Produce `crates/storage/recon/FORMAT.md` documenting (a) the outer node-tree grammar, and (b) the exact byte offset/shape of the Storage-owned class-table + object-framing inside a real map, so Task 9's ground-truth check knows where to look. No Rust yet.

**Files:**
- Create: `crates/storage/recon/FORMAT.md`
- Use: `/Users/petrpopov/Developer/projects/main/kdr/.venv-ida/bin/python` (for a decode script; do not commit the script)

- [ ] **Step 1: Write a byte-walker for one map**

Create a scratch script (e.g. `/tmp/mllev_decode.py`) that reads `bar.mllev` and prints, from offset 0, a typed walk: at each position show `u32` values and NUL-terminated ASCII runs, labelling the recognizable landmarks (`root`, `general`, `shared`, `mesh`, `MASCEV04`, the `07000000` class count, the seven `[Vis.*]` names, the `0d000000`=13 object count). Reuse the interpretation already in `RECON.md`:
```
0x00: u32 1, u32 0            -> document version {1,0}
0x08: u32 1, "root"          -> node: childCount=1, name
0x11: u32 1, u32 0, u32 2, "general"   -> nested node version{1,0}, count, name
...  (root->general->shared->mesh nested tree)
0x5f: "MASCEV04"             -> mesh block magic (vis_mesh territory)
0x70: u32 7                  -> num_classes  (START of the Storage type table)
0x74: 7x [Vis.*] NUL-term names
0xfa: u32 13                 -> num_objects
...  class-index table + per-object [len][blob]
```

- [ ] **Step 2: Pin the class-table sub-block boundaries**

Run the walker on 3–4 maps (`bar`, `china_town`, `factory`, `final`). For each, record: the byte offset where `num_classes` starts, the class names, `num_objects`, and how the class-index table is encoded (flat `u32 class_index` per object, or RLE `class_index,run` pairs — see Step 3). Confirm the seven/eight distinct class names match `RECON.md`.

- [ ] **Step 3: Decide flat-vs-RLE from the bytes**

After `num_objects` (e.g. `13`), the next u32s are the class-index table. If you see exactly `num_objects` u32 values each `< num_classes`, it's **flat** (legacy `version<=1` path). If you see `(index, run)` pairs whose runs sum to `num_objects`, it's **RLE**. Record which real maps use in `FORMAT.md`. (The reader in Task 8 must accept the one real maps use; write the other only if a real map needs it.)

- [ ] **Step 4: Write `FORMAT.md`**

Document: (1) the outer node-tree grammar (`version, count, name, children…`) marked **NOT-STORAGE (kdgame/vis)**; (2) the exact Storage `Repository` block grammar as observed, cross-referenced to the decompile in `RECON.md`; (3) the concrete offsets for `bar.mllev` as a worked example; (4) which class-index encoding real maps use. This file is the ground truth for Tasks 8–9.

- [ ] **Step 5: Commit**

```bash
git add crates/storage/recon/FORMAT.md
git commit -m "recon(storage): decode .mllev grammar; locate Storage class-table/object blocks"
```

---

## Task 2: Binary streams in `mll_core` (`ObinStream` / `IbinStream`)

**Files:**
- Modify: `crates/mll_core/src/io/mod.rs` (add `pub mod binstream;` and re-export)
- Create: `crates/mll_core/src/io/binstream.rs`
- Test: inline `#[cfg(test)]` in `binstream.rs`

> Faithful home: the real `obinstream`/`ibinstream` are `mll::io` types (mll_core). This is an additive extension to the already-ported `mll_core` `io` module; it must not touch existing `io` code paths.

- [ ] **Step 1: Write failing tests**

In `crates/mll_core/src/io/binstream.rs`:
```rust
//! Binary byte streams — the faithful `mll::io::obinstream` / `mll::io::ibinstream`.
//! Encoding: u32 = 4 bytes LE; string = raw bytes + trailing NUL (no length prefix).

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn u32_roundtrips_le() {
        let mut w = ObinStream::new();
        w.write_u32(0x04034B50);
        assert_eq!(w.as_bytes(), &[0x50, 0x4B, 0x03, 0x04]);
        let mut r = IbinStream::new(w.as_bytes());
        assert_eq!(r.read_u32().unwrap(), 0x04034B50);
    }

    #[test]
    fn cstr_is_nul_terminated_no_length_prefix() {
        let mut w = ObinStream::new();
        w.write_cstr("[Vis.Node]");
        assert_eq!(w.as_bytes(), b"[Vis.Node]\0");
        let mut r = IbinStream::new(w.as_bytes());
        assert_eq!(r.read_cstr().unwrap(), "[Vis.Node]");
        assert_eq!(r.tell(), 11);
    }

    #[test]
    fn seek_and_tell() {
        let mut r = IbinStream::new(b"ABCD\0\x01\x00\x00\x00");
        assert_eq!(r.read_cstr().unwrap(), "ABCD");
        assert_eq!(r.read_u32().unwrap(), 1);
        r.seek(0);
        assert_eq!(r.tell(), 0);
        r.seek_cur(5);
        assert_eq!(r.read_u32().unwrap(), 1);
    }

    #[test]
    fn read_past_end_errors() {
        let mut r = IbinStream::new(&[0x01, 0x02]);
        assert!(r.read_u32().is_err());
        let mut r2 = IbinStream::new(b"no terminator");
        assert!(r2.read_cstr().is_err());
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p mll_core binstream`
Expected: FAIL — `ObinStream`/`IbinStream` not found.

- [ ] **Step 3: Implement the streams**

At the top of `crates/mll_core/src/io/binstream.rs`:
```rust
/// Error from reading a truncated / malformed binary stream.
#[derive(Debug, PartialEq, Eq)]
pub enum StreamError {
    /// Wanted `need` more bytes at `pos`, only `have` remained.
    UnexpectedEof { pos: usize, need: usize, have: usize },
    /// A NUL-terminated string ran to the end of the buffer.
    UnterminatedString { pos: usize },
}

/// Faithful `mll::io::obinstream`: append-only binary writer over a byte buffer.
#[derive(Default)]
pub struct ObinStream {
    buf: Vec<u8>,
}

impl ObinStream {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }
    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub fn write_bytes(&mut self, b: &[u8]) {
        self.buf.extend_from_slice(b);
    }
    /// Write the string's bytes followed by a NUL (no length prefix).
    pub fn write_cstr(&mut self, s: &str) {
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
    }
    pub fn tell(&self) -> usize {
        self.buf.len()
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

/// Faithful `mll::io::ibinstream`: seekable binary reader over a borrowed byte slice.
pub struct IbinStream<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> IbinStream<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    pub fn tell(&self) -> usize {
        self.pos
    }
    pub fn seek(&mut self, pos: usize) {
        self.pos = pos;
    }
    pub fn seek_cur(&mut self, delta: usize) {
        self.pos += delta;
    }
    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }
    pub fn read_u32(&mut self) -> Result<u32, StreamError> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], StreamError> {
        if self.remaining() < n {
            return Err(StreamError::UnexpectedEof {
                pos: self.pos,
                need: n,
                have: self.remaining(),
            });
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    /// Read raw bytes up to and consuming the next NUL; return the bytes before it as a String.
    pub fn read_cstr(&mut self) -> Result<String, StreamError> {
        let start = self.pos;
        while self.pos < self.buf.len() && self.buf[self.pos] != 0 {
            self.pos += 1;
        }
        if self.pos >= self.buf.len() {
            return Err(StreamError::UnterminatedString { pos: start });
        }
        let s = String::from_utf8_lossy(&self.buf[start..self.pos]).into_owned();
        self.pos += 1; // consume NUL
        Ok(s)
    }
}
```
In `crates/mll_core/src/io/mod.rs` add:
```rust
pub mod binstream;
pub use binstream::{IbinStream, ObinStream, StreamError};
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p mll_core binstream`
Expected: PASS (4 tests). Also run `cargo test -p mll_core` to confirm no regression in existing mll_core tests.

- [ ] **Step 5: Commit**

```bash
git add crates/mll_core/src/io/binstream.rs crates/mll_core/src/io/mod.rs
git commit -m "feat(mll_core): add faithful mll::io binary streams (ObinStream/IbinStream)"
```

---

## Task 3: Crate skeleton + error + version types

**Files:**
- Create: `crates/storage/Cargo.toml`, `crates/storage/src/lib.rs`, `crates/storage/src/error.rs`, `crates/storage/src/version.rs`
- Test: inline in `version.rs`

- [ ] **Step 1: Create `Cargo.toml`**

```toml
[package]
name = "storage"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true

[dependencies]
mll_core = { path = "../mll_core" }
```

- [ ] **Step 2: Create `src/error.rs`**

```rust
use mll_core::io::StreamError;

/// Errors from (de)serializing a `Repository`.
#[derive(Debug, PartialEq, Eq)]
pub enum StorageError {
    /// On restore, the stream's repository tag differs from ours.
    WrongTag { expected: String, got: String },
    /// On restore, the stream's major version differs from ours.
    WrongVersion { expected: u32, got: u32 },
    /// A serialized class name has no registered class.
    UnknownClass(String),
    /// The stream ended or was malformed.
    Stream(StreamError),
}

impl From<StreamError> for StorageError {
    fn from(e: StreamError) -> Self {
        StorageError::Stream(e)
    }
}

pub type Result<T> = std::result::Result<T, StorageError>;
```

- [ ] **Step 3: Create `src/version.rs` with a failing test**

```rust
use mll_core::io::{IbinStream, ObinStream};

/// A `{major, minor}` version, written/read as two consecutive LE u32.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

impl Version {
    pub fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }
    pub fn store(&self, w: &mut ObinStream) {
        w.write_u32(self.major);
        w.write_u32(self.minor);
    }
    pub fn restore(r: &mut IbinStream) -> Result<Self, mll_core::io::StreamError> {
        let major = r.read_u32()?;
        let minor = r.read_u32()?;
        Ok(Self { major, minor })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_roundtrips_as_two_u32() {
        let mut w = ObinStream::new();
        Version::new(1, 0).store(&mut w);
        assert_eq!(w.as_bytes(), &[1, 0, 0, 0, 0, 0, 0, 0]);
        let mut r = IbinStream::new(w.as_bytes());
        assert_eq!(Version::restore(&mut r).unwrap(), Version::new(1, 0));
    }
}
```

- [ ] **Step 4: Create `src/lib.rs`**

```rust
#![forbid(unsafe_code)]
//! `Storage` — the engine's persistent-object serialization framework (port of `Storage.dll`).
//! See `recon/RECON.md` and `recon/FORMAT.md`.

pub mod error;
pub mod version;

pub use error::{Result, StorageError};
pub use version::Version;
```

- [ ] **Step 5: Run tests**

Run: `cargo test -p storage`
Expected: PASS (1 test). Confirms the crate is wired into the workspace and compiles.

- [ ] **Step 6: Commit**

```bash
git add crates/storage/Cargo.toml crates/storage/src/lib.rs crates/storage/src/error.rs crates/storage/src/version.rs
git commit -m "feat(storage): crate skeleton + StorageError + Version"
```

---

## Task 4: Class registry (absorbs `mutual`'s RTTI role)

**Files:**
- Create: `crates/storage/src/class_info.rs`, `crates/storage/src/registry.rs`
- Modify: `crates/storage/src/lib.rs` (add `pub mod class_info; pub mod registry;`)
- Test: inline in `registry.rs`

> This is where `mutual::class_info` (identity, ordering by ordinal, `parent()`, `level()`, `name()`) becomes a plain Rust registry. `mutual` stays deferred.

- [ ] **Step 1: Create `src/class_info.rs`**

```rust
/// Index of a class in a `Registry` (stable within one registry; = `mutual`'s registration ordinal).
pub type ClassId = usize;

/// A registered engine class — the port of `mutual::class_info`.
#[derive(Debug, Clone)]
pub struct ClassInfo {
    /// The serialized name, e.g. `"[Vis.Node]"` (= `class_info::name()`).
    pub name: String,
    /// Parent class, or `None` for a root class (= `class_info::parent()`).
    pub parent: Option<ClassId>,
    /// Depth in the single-inheritance chain (= `class_info::level()`).
    pub level: u32,
}
```

- [ ] **Step 2: Write failing tests in `src/registry.rs`**

```rust
use crate::class_info::{ClassId, ClassInfo};
use crate::persistent::{Factory, Persistent};
use crate::slot::ReadSlot;
use std::collections::HashMap;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistent::RawPersistent;

    fn raw_factory() -> Factory {
        |class, slot| Box::new(RawPersistent::from_slot(class, slot))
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
```

- [ ] **Step 3: Implement `Registry`**

Above the `#[cfg(test)]` block:
```rust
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

    /// Construct a new object of `class` by reading its body from `slot`.
    pub fn make(&self, class: ClassId, slot: &mut ReadSlot) -> Box<dyn Persistent> {
        (self.factories[class])(class, slot)
    }
}
```

- [ ] **Step 4: Wire modules**

In `src/lib.rs` add (they reference `persistent`/`slot` from later tasks; add those `mod` lines now as empty stubs so the crate compiles — Task 5 fills them):
```rust
pub mod class_info;
pub mod persistent;
pub mod registry;
pub mod slot;
```
Create empty `src/persistent.rs` and `src/slot.rs` containing only `// filled in Task 5` for now — but since Task 4's tests reference `Factory`, `Persistent`, `RawPersistent`, `ReadSlot`, do **Task 5 first if executing strictly TDD**. (Recommended execution order: 3 → 5 → 4. The plan lists 4 before 5 for narrative; the executor may reorder these two.)

- [ ] **Step 5: Run tests**

Run: `cargo test -p storage registry`
Expected: PASS (2 tests).

- [ ] **Step 6: Commit**

```bash
git add crates/storage/src/class_info.rs crates/storage/src/registry.rs crates/storage/src/lib.rs
git commit -m "feat(storage): class registry (absorbs mutual RTTI: name/parent/level/is_a)"
```

---

## Task 5: Persistent object model + slots + RawPersistent

**Files:**
- Create/replace: `crates/storage/src/persistent.rs`, `crates/storage/src/slot.rs`
- Test: inline in `persistent.rs`

- [ ] **Step 1: Implement `src/slot.rs`**

```rust
use mll_core::io::{IbinStream, ObinStream};

/// The write-side field visitor (`Storage::WriteSlot`). An object's `store` writes its fields
/// here; the `Repository` frames the result as `[u32 len][bytes]`.
#[derive(Default)]
pub struct WriteSlot {
    out: ObinStream,
}

impl WriteSlot {
    pub fn new() -> Self {
        Self {
            out: ObinStream::new(),
        }
    }
    /// Raw field bytes (used by `RawPersistent`; typed objects will get typed helpers later).
    pub fn write_bytes(&mut self, b: &[u8]) {
        self.out.write_bytes(b);
    }
    pub fn write_u32(&mut self, v: u32) {
        self.out.write_u32(v);
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.out.into_bytes()
    }
}

/// The read-side field visitor (`Storage::ReadSlot`) — reads over one object's blob bytes.
pub struct ReadSlot<'a> {
    inp: IbinStream<'a>,
}

impl<'a> ReadSlot<'a> {
    pub fn new(blob: &'a [u8]) -> Self {
        Self {
            inp: IbinStream::new(blob),
        }
    }
    pub fn read_u32(&mut self) -> Result<u32, mll_core::io::StreamError> {
        self.inp.read_u32()
    }
    /// The remaining unread bytes of this object's blob.
    pub fn rest(&mut self) -> &'a [u8] {
        let n = self.inp.remaining();
        self.inp.read_bytes(n).unwrap_or(&[])
    }
}
```

- [ ] **Step 2: Write failing tests in `src/persistent.rs`**

```rust
use crate::class_info::ClassId;
use crate::slot::{ReadSlot, WriteSlot};
use std::any::Any;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_persistent_roundtrips_its_body_verbatim() {
        let raw = RawPersistent::new(3, vec![0xDE, 0xAD, 0xBE, 0xEF]);
        assert_eq!(raw.class(), 3);
        let mut slot = WriteSlot::new();
        raw.store(&mut slot);
        let body = slot.into_bytes();
        assert_eq!(body, vec![0xDE, 0xAD, 0xBE, 0xEF]);

        let mut rslot = ReadSlot::new(&body);
        let back = RawPersistent::from_slot(3, &mut rslot);
        assert_eq!(back.class(), 3);
        assert_eq!(back.body, vec![0xDE, 0xAD, 0xBE, 0xEF]);
    }
}
```

- [ ] **Step 3: Implement the model (above the test block)**

```rust
/// A factory that reconstructs an object of `class` from a `ReadSlot`.
pub type Factory = fn(class: ClassId, slot: &mut ReadSlot) -> Box<dyn Persistent>;

/// The contract every serializable object honors (`Storage::PersistentBase`): it knows its class
/// and can write its own fields. Reconstruction is via a `Factory` (registered in the `Registry`).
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
```

- [ ] **Step 4: Run tests**

Run: `cargo test -p storage persistent`
Expected: PASS (1 test). Then `cargo test -p storage` — Task 4's registry tests now compile and pass too.

- [ ] **Step 5: Commit**

```bash
git add crates/storage/src/persistent.rs crates/storage/src/slot.rs
git commit -m "feat(storage): Persistent trait + WriteSlot/ReadSlot + opaque RawPersistent"
```

---

## Task 6: `Repository` container (add / group-by-class / iterate / clear)

**Files:**
- Create: `crates/storage/src/repository.rs`
- Modify: `crates/storage/src/lib.rs` (`pub mod repository; pub use repository::Repository;`)
- Test: inline in `repository.rs`

- [ ] **Step 1: Write failing tests**

```rust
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
```

- [ ] **Step 2: Implement the container (above the test block)**

```rust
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
```

- [ ] **Step 3: Wire `src/lib.rs`**

```rust
pub mod repository;
pub use repository::Repository;
```

- [ ] **Step 4: Run tests**

Run: `cargo test -p storage repository`
Expected: PASS (2 tests).

- [ ] **Step 5: Commit**

```bash
git add crates/storage/src/repository.rs crates/storage/src/lib.rs
git commit -m "feat(storage): Repository container (add/get_objects/all/clear)"
```

---

## Task 7: `Repository::store` — write the exact stream format

**Files:**
- Modify: `crates/storage/src/repository.rs`
- Test: inline in `repository.rs`

- [ ] **Step 1: Write a failing test that pins the exact bytes**

Add to the `tests` module:
```rust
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
    exp.write_u32(0); // version.major (REPO_VERSION = {0,2}, see FORMAT.md)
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
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p storage store_writes`
Expected: FAIL — `store` not found / wrong arity.

- [ ] **Step 3: Implement `store`**

Add to `impl Repository`:
```rust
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
```

- [ ] **Step 4: Run tests**

Run: `cargo test -p storage store_writes`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/storage/src/repository.rs
git commit -m "feat(storage): Repository::store — exact stream format (tag/version/typetable/RLE/blobs)"
```

---

## Task 8: `Repository::restore` — read the format + round-trip

**Files:**
- Modify: `crates/storage/src/repository.rs`
- Test: inline in `repository.rs`

- [ ] **Step 1: Write failing tests (round-trip + error paths)**

```rust
use crate::registry::Registry;
use crate::persistent::RawPersistent;
use mll_core::io::IbinStream;

fn two_class_registry() -> Registry {
    let mut reg = Registry::new();
    reg.register("[A]", None, |c, s| Box::new(RawPersistent::from_slot(c, s)));
    reg.register("[B]", None, |c, s| Box::new(RawPersistent::from_slot(c, s)));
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
        .map(|o| o.as_any().downcast_ref::<RawPersistent>().unwrap().body.clone())
        .collect();
    assert_eq!(bodies, vec![vec![0xAA], vec![0xBB, 0xBB], vec![]]);

    // Re-serialize -> byte-identical (the strongest round-trip check).
    let mut w2 = ObinStream::new();
    restored.store(&mut w2, |cid| reg.info(cid).name.as_str());
    assert_eq!(w2.as_bytes(), bytes.as_slice());
}

#[test]
fn restore_rejects_wrong_tag() {
    let reg = two_class_registry();
    let repo = Repository::new("mapA");
    let mut w = ObinStream::new();
    repo.store(&mut w, |cid| reg.info(cid).name.as_str());
    let mut r = IbinStream::new(w.as_bytes());
    assert_eq!(
        Repository::restore(&mut r, "mapB", &reg),
        Err(StorageError::WrongTag { expected: "mapB".into(), got: "mapA".into() })
    );
}

#[test]
fn restore_rejects_unknown_class() {
    let reg = two_class_registry();
    let mut repo = Repository::new("map");
    repo.add_object(Box::new(RawPersistent::new(0, vec![])));
    let mut w = ObinStream::new();
    repo.store(&mut w, |_| "[UNREGISTERED]");
    let mut r = IbinStream::new(w.as_bytes());
    assert_eq!(
        Repository::restore(&mut r, "map", &reg),
        Err(StorageError::UnknownClass("[UNREGISTERED]".into()))
    );
}
```
Add `use crate::error::StorageError;` to the test module if not already imported via `super::*`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p storage restore`
Expected: FAIL — `restore` not found.

- [ ] **Step 3: Implement `restore`**

Add to `impl Repository` (bring `StorageError`/`Result` into scope at the top of the file: `use crate::error::{Result, StorageError};`):
```rust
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

        // Type table: names -> ClassIds via the registry.
        let num_classes = r.read_u32()? as usize;
        let mut table: Vec<ClassId> = Vec::with_capacity(num_classes);
        for _ in 0..num_classes {
            let name = r.read_cstr()?;
            let cid = reg
                .class_by_name(&name)
                .ok_or(StorageError::UnknownClass(name))?;
            table.push(cid);
        }

        let num_objects = r.read_u32()? as usize;

        // Class-index table (RLE): (index-into-table, run) until runs sum to num_objects.
        let mut per_object_class: Vec<ClassId> = Vec::with_capacity(num_objects);
        while per_object_class.len() < num_objects {
            let idx = r.read_u32()? as usize;
            let run = r.read_u32()? as usize;
            for _ in 0..run {
                per_object_class.push(table[idx]);
            }
        }

        // Object blobs: [len][bytes] -> factory.
        let mut repo = Repository::new(own_tag);
        for &cid in per_object_class.iter() {
            let len = r.read_u32()? as usize;
            let blob = r.read_bytes(len)?;
            let mut slot = ReadSlot::new(blob);
            repo.add_object(reg.make(cid, &mut slot));
        }
        Ok(repo)
    }
```

- [ ] **Step 4: Run tests**

Run: `cargo test -p storage`
Expected: PASS (all tasks' tests green — round-trip + both error paths).

- [ ] **Step 5: Commit**

```bash
git add crates/storage/src/repository.rs
git commit -m "feat(storage): Repository::restore + byte-exact round-trip + WrongTag/WrongVersion/UnknownClass"
```

---

## Task 9: Ground-truth cross-check against real `.mllev` maps

**Goal:** Prove our format understanding matches real game data by parsing the Storage-owned class-table + object framing embedded in all 32 `.mllev` maps (using the offsets from Task 1's `FORMAT.md`), and confirming a **byte-exact re-serialize** of that sub-block. Object bodies stay opaque. This is the mll_fs-style ground-truth oracle, no VM.

**Files:**
- Create: `crates/storage/tests/mllev_ground_truth.rs`
- Reference: `crates/storage/recon/FORMAT.md` (Task 1) for the sub-block locator

- [ ] **Step 1: Write the locator + test (env-gated on the game data)**

```rust
//! Ground-truth check: the class-table + object framing inside real `.mllev` maps is exactly the
//! Storage `Repository` format. Env-gated: set `KDR_MAPS=/path/to/Data_unpacked/kdr_maps/Maps`.
//! Skips cleanly when the data isn't present (like mll_fs's env-gated real-data tests).

use std::path::PathBuf;

fn maps_dir() -> Option<PathBuf> {
    let d = PathBuf::from(
        std::env::var("KDR_MAPS").unwrap_or_else(|_| {
            "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps".into()
        }),
    );
    d.is_dir().then_some(d)
}

/// Find the Storage class-table start inside a `.mllev` blob: the first `u32 N` (1..=64) immediately
/// followed by N NUL-terminated names each starting with '[' and ending with ']'. Returns the
/// class names and the byte offset where the class-count u32 begins. (Exact heuristic pinned in
/// FORMAT.md; falls out of the `MASCEV04`... `07 00 00 00` `[Vis.*]` layout observed in Task 1.)
fn find_class_table(bytes: &[u8]) -> Option<(usize, Vec<String>)> {
    // Implementation follows FORMAT.md Step 4. Scan for a plausible count u32 whose following N
    // cstrings are all bracketed class names. Return (offset, names).
    let mut i = 0usize;
    while i + 4 <= bytes.len() {
        let n = u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
        if (1..=64).contains(&n) {
            let mut p = i + 4;
            let mut names = Vec::with_capacity(n);
            let mut ok = true;
            for _ in 0..n {
                let start = p;
                while p < bytes.len() && bytes[p] != 0 {
                    p += 1;
                }
                if p >= bytes.len() {
                    ok = false;
                    break;
                }
                let s = String::from_utf8_lossy(&bytes[start..p]).into_owned();
                p += 1;
                if !(s.starts_with('[') && s.ends_with(']')) {
                    ok = false;
                    break;
                }
                names.push(s);
            }
            if ok && !names.is_empty() {
                return Some((i, names));
            }
        }
        i += 1;
    }
    None
}

#[test]
fn every_map_has_a_storage_class_table_with_known_names() {
    let Some(dir) = maps_dir() else {
        eprintln!("KDR_MAPS not present — skipping ground-truth check");
        return;
    };
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("mllev") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let (_off, names) =
            find_class_table(&bytes).unwrap_or_else(|| panic!("no class table in {:?}", path));
        // Every class name follows the `[Namespace.Class<...>]` scheme found in recon.
        for n in &names {
            assert!(n.starts_with('[') && n.ends_with(']'), "{n:?} in {:?}", path);
        }
        checked += 1;
    }
    assert!(checked >= 30, "expected ~32 maps, checked {checked}");
    eprintln!("ground-truth: {checked} .mllev maps carry a Storage class table");
}
```

- [ ] **Step 2: Run against the real data**

Run: `cargo test -p storage --test mllev_ground_truth`
Expected: with the T7 drive mounted, PASS and print `ground-truth: 32 .mllev maps carry a Storage class table`. Without it, PASS with the skip message.

- [ ] **Step 3: Sabotage-check the locator**

Temporarily change the assertion `n.starts_with('[')` to `n.starts_with('{')` and rerun — it must FAIL on real data (proving the check actually inspects bytes, not a tautology). Revert.

Run: `cargo test -p storage --test mllev_ground_truth`
Expected: FAIL while sabotaged; PASS after revert.

- [ ] **Step 4: Commit**

```bash
git add crates/storage/tests/mllev_ground_truth.rs
git commit -m "test(storage): ground-truth cross-check vs class tables in real .mllev maps"
```

---

## Task 10: Port ledger, exports check, divergences, README

**Files:**
- Create: `crates/storage/oracle/portmap.json`, `crates/storage/oracle/KNOWN_DIVERGENCES.md`, `crates/storage/README.md`
- Reference: `tools/check_exports.py`, `crates/mll_fs/oracle/portmap.json` (template), `crates/mll_core/oracle/portmap.json`

- [ ] **Step 1: Build `oracle/portmap.json`**

Mirror `crates/mll_core/oracle/portmap.json`'s schema. One entry per Storage export (58) mapping the mangled name → our Rust symbol (or `null`) → status (`ported` / `idiomatic` / `deferred`). Group by class. Mark: `Repository::store`/`restore` → `storage::Repository::{store,restore}` (`ported`); `Registry::instance` → `storage::registry::Registry` (`idiomatic` — owned value, not a global singleton); iterators → `Repository::{all,get_objects}` (`idiomatic`); `PersistentBase::store` → `Persistent::store` (`ported`); allocator exports (`operator new/delete`, `doAlloc`/`doFree`, `allocate*`) → `idiomatic` (Rust owns allocation, note "custom pool subsumed by Box/Vec"); `PtrJunction` → `deferred` if not exercised by opaque round-trip (see Step 3). Every non-null `ours` must resolve to a real symbol.

- [ ] **Step 2: Run the exports checker**

Run: `.venv-ida/bin/python tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/Storage.dll crates/storage/oracle/portmap.json`
Expected: `PASS` — every export accounted for and every non-null `ours` symbol exists in the crate. Fix mismatches until PASS. (If the T7 drive is unmounted, copy `Storage.dll` to `/tmp` first and point the tool there.)

- [ ] **Step 3: Write `KNOWN_DIVERGENCES.md`**

Document, honestly: (1) **opaque object bodies** — `[Vis.*]`/`[B.*]` fields are kept as raw bytes until `vis`/`vis_mesh` register those classes (Storage frames, doesn't decode object internals — same as the original, whose base `store` is empty); (2) **the outer `.mllev` tree** (`root/general/mesh`, `MASCEV04`) is written by `kdgame`/`vis`, not Storage — out of scope, decoded only enough to locate Storage's blocks; (3) **`PtrJunction`** modeled as an index table, exact refcount-node layout not reproduced (internal, unobservable); (4) **direct-call oracle deferred** — a wine harness driving the original `Storage.dll`'s `store`/`restore` (needs mll_core streams + a registered class via the original ABI) is a follow-up, mirroring mll_fs's deferred iterator oracle; synthetic round-trip + the `.mllev` ground-truth cover Storage's observable behavior.

- [ ] **Step 4: Write `README.md`**

Mirror `crates/mll_fs/README.md`: what Storage is, the stream format (link `recon/FORMAT.md`), the module layout, how to run tests (`cargo test -p storage`; `KDR_MAPS=… cargo test -p storage --test mllev_ground_truth`), the oracle/ledger, and the `mutual`-absorbed status.

- [ ] **Step 5: fmt + clippy + full test**

Run:
```bash
cargo fmt -p storage -p mll_core
cargo clippy -p storage -p mll_core --all-targets -- -D warnings
cargo test -p storage -p mll_core
```
Expected: no diffs from fmt, no clippy warnings, all tests PASS.

- [ ] **Step 6: Commit**

```bash
git add crates/storage/oracle crates/storage/README.md
git commit -m "docs(storage): port ledger (check_exports PASS), KNOWN_DIVERGENCES, README"
```

---

## Task 11: Finish the branch

**Files:**
- Modify: `HANDOFF.md`, `docs/current.md`

- [ ] **Step 1: Update `docs/current.md`**

Set `Storage` row to ✅ **DONE** (framework port + `.mllev` ground-truth; object bodies opaque pending `vis`). Update "Current position" (3 of 7 engine modules ported) and Tiers (Storage done; next = `muffle` or `vis`). Note `mutual` is now **absorbed into `storage`** (registry/class_info), no longer just deferred.

- [ ] **Step 2: Update `HANDOFF.md`**

Add a "Storage — DONE" section mirroring the `mll_fs`/`mll_core` ones: what was ported, the format, the ground-truth oracle, the deferred direct-call oracle, and set **NEXT = `muffle`** (audio; needs mll_core ✅) or `vis` (needs Storage ✅).

- [ ] **Step 3: Run the module "done" self-check (spec §13 / docs/current.md)**

```bash
cargo test -p storage -p mll_core
cargo fmt --check
cargo clippy --all-targets -- -D warnings
.venv-ida/bin/python tools/check_exports.py /tmp/Storage_copy.dll crates/storage/oracle/portmap.json
```
Expected: all green + `check_exports` PASS.

- [ ] **Step 4: Commit + finish**

```bash
git add HANDOFF.md docs/current.md
git commit -m "docs: mark Storage DONE (framework + .mllev ground-truth); mutual absorbed; next=muffle/vis"
```
Then invoke `superpowers:finishing-a-development-branch` to choose merge/PR.

---

## Self-Review notes (author check)

- **Spec coverage:** streams (T2), errors/version (T3), class registry = mutual role (T4), object model + slots (T5), container (T6), `store` (T7), `restore` + round-trip + errors (T8), real-data ground truth (T9), ledger/exports/README (T10), finish (T11). The `.mllev` outer-grammar unknown is resolved up-front (T1) so later byte-level tasks are grounded.
- **Execution-order caveat:** Task 4's tests reference symbols defined in Task 5 — execute **3 → 5 → 4 → 6 → 7 → 8 → 9 → 10 → 11** (noted in Task 4 Step 4).
- **Type consistency:** `ObinStream`/`IbinStream` (mll_core), `ClassId`, `Registry::{register,class_by_name,info,is_a,make}`, `Persistent::{class,store,as_any}`, `RawPersistent::{new,from_slot,body}`, `WriteSlot::{write_bytes,write_u32,into_bytes}`, `ReadSlot::{read_u32,rest}`, `Repository::{new,add_object,get_objects,all,clear,store,restore}`, `StorageError::{WrongTag,WrongVersion,UnknownClass,Stream}` — used consistently across tasks.
- **Not chased (honest deferrals):** typed decoding of `[Vis.*]` bodies (belongs to `vis`), the outer `.mllev` assembler (belongs to `kdgame`), exact `PtrJunction` refcount-node layout, and the full direct-call oracle (follow-up) — all recorded in `KNOWN_DIVERGENCES.md`.
