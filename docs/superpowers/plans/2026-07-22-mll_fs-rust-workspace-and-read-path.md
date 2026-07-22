# mll_fs (Rust) — Workspace + Read Path Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stand up the Rust cargo workspace and reimplement `mll_fs`'s `.pak` **read path** + `fs_path` + `mask` in pure safe Rust (`crates/mll_fs`), verified by the byte-exact oracle against `Data_unpacked/`, and **remove the C++ first pass**. This is Plan 1 of the full-`mll_fs` port (spec: `docs/superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`).

**Architecture:** Root cargo workspace; one crate per engine module (`crates/mll_fs` first). Logic is pure safe Rust (`#![forbid(unsafe_code)]`), pure-Rust deps only (`miniz_oxide` for DEFLATE, `regex` for masks). Modules mirror the original classes one file each. The read path (ZipCrypto decrypt + raw inflate + CRC verify) is a direct translation of the already-oracle-validated C++ logic. Verification = `cargo test`: unit tests (reference vectors / committed fixtures) + the byte-exact `data_unpacked_oracle` (reads real paks, compares to `Data_unpacked/`).

**Tech Stack:** Rust 2021, cargo workspace, `miniz_oxide`, `regex`. Builds/tests/runs natively on macOS. No VM, no Frida, no C toolchain.

---

## Background (established — do not re-derive)

- The `.pak` format is standard ZIP: **ZipCrypto** (traditional PKWARE) + **method 0 (stored) / 8 (deflate)**. Password `[removed]*******************`. Ground truth: `/Volumes/T7/Games/ParadiseCrackedRemaster/Data/*.pak` extracted verbatim to `.../Data_unpacked/` (`Data_unpacked/<pakname-without-.pak>/<entry>` == the pak entry, byte-exact — confirmed).
- The algorithms are already implemented and **oracle-validated in C++** (203/203 entries of `kdr_scripts.pak` byte-identical). This plan **translates that C++ to Rust**; the C++ files are the reference during translation, then removed (Task 11). Recon: `mll_fs/recon/RECON.md`. ABI map: `mll_fs/faithful/oracle/map/mll_fs.json`.
- Normalization rules (`fs_path::analyzeRawData`, from recon): lowercase (ASCII/C-locale), `\`→`/`, strip one leading `/`, strip one trailing `/`, split on `/` (no `.`/`..` collapsing).
- Mask rules (`mask_regex`, from recon): escape metachars `[ ] \ + { } | ^ . - $`; `*+` → `[a-zA-Z0-9_\`~!@#$%^&.{}() -]*`; `?` → one of that class (class excludes `/`).
- Reference test vectors (regenerate with the inlined Python if needed):
  - ZipCrypto: password `"test"`, plaintext `{0..7}` → ciphertext `df df 8a 8c bd b0 fb 9c`.
  - Inflate: raw-DEFLATE of `("The quick brown fox jumps over the lazy dog.\n" * 4)` (180 B) = the bytes in Task 4.
- Fixtures exist in the C++ tree: `mll_fs/faithful/tests/data/{enc_tiny.pak,tiny.zip}` — migrate them (Task 1).
- **miniz_oxide API:** `miniz_oxide::inflate::decompress_to_vec(&[u8]) -> Result<Vec<u8>, _>` decompresses a **raw** DEFLATE stream (no zlib header) — exactly ZIP method 8.

## File Structure (created by this plan)
```
Cargo.toml                              # [workspace] members = ["crates/*"]
crates/mll_fs/
  Cargo.toml                            # deps: miniz_oxide, regex
  src/
    lib.rs                              # #![forbid(unsafe_code)] + module tree + pub re-exports
    crc32.rs                            # CRC-32 (ZIP checksum + ZipCrypto schedule)
    zipcrypto.rs                        # traditional PKWARE stream cipher
    inflate.rs                          # raw DEFLATE via miniz_oxide (thin wrapper)
    zip_archive.rs                      # EOCD + central-directory parse -> Vec<ZipEntry>
    pak.rs                              # PakReader: open/read/exists/size (read path)
    fs_path.rs                          # FsPath: normalization + component iterator
    mask.rs                             # Mask: DOS mask -> regex
  tests/
    zipcrypto.rs inflate.rs zip_archive.rs pak_read.rs fs_path.rs mask.rs
    data_unpacked_oracle.rs             # byte-exact vs Data_unpacked/ (env-gated)
  testdata/{enc_tiny.pak, tiny.zip}     # migrated fixtures
  recon/RECON.md                        # migrated
  oracle/map/mll_fs.json                # migrated
  oracle/portmap.json                   # NEW: port ledger (read-path exports seeded)
  README.md
```
(The C++ `mll_fs/faithful/` and `mll_fs/recon/` are removed in Task 11 after migration.)

---

### Task 1: Workspace + crate skeleton + migrate fixtures

**Files:** Create `Cargo.toml` (root), `crates/mll_fs/Cargo.toml`, `crates/mll_fs/src/lib.rs`; migrate `recon/RECON.md`, `testdata/*`, `oracle/map/mll_fs.json`.

- [ ] **Step 1: Root workspace `Cargo.toml`**
```toml
[workspace]
resolver = "2"
members = ["crates/*"]
```

- [ ] **Step 2: `crates/mll_fs/Cargo.toml`**
```toml
[package]
name = "mll_fs"
version = "0.1.0"
edition = "2021"
description = "Faithful cross-platform reimplementation of the KDR engine's mll_fs VFS / .pak reader"

[dependencies]
miniz_oxide = "0.8"
regex = "1"
```

- [ ] **Step 3: `crates/mll_fs/src/lib.rs`** (module tree; grows per task)
```rust
//! `mll_fs` — cross-platform Rust reimplementation of the KDR engine's virtual
//! filesystem / `.pak` reader. Behavior-faithful to the stock 1.64 `mll_fs.dll`,
//! verified by the differential oracle (see `oracle/`, `recon/RECON.md`).
#![forbid(unsafe_code)]

pub mod crc32;
pub mod zipcrypto;
pub mod inflate;
pub mod zip_archive;
pub mod pak;
pub mod fs_path;
pub mod mask;

pub use fs_path::FsPath;
pub use mask::Mask;
pub use pak::PakReader;
pub use zip_archive::ZipEntry;
```
(Create each `src/*.rs` as an empty file for now so `cargo` parses; each is filled in its task. An empty module file is valid Rust.)

- [ ] **Step 4: Migrate assets** (copy, don't delete C++ yet — removal is Task 11)
```bash
mkdir -p crates/mll_fs/{testdata,recon,oracle/map}
cp mll_fs/faithful/tests/data/enc_tiny.pak crates/mll_fs/testdata/
cp mll_fs/faithful/tests/data/tiny.zip     crates/mll_fs/testdata/
cp mll_fs/recon/RECON.md                    crates/mll_fs/recon/RECON.md
cp mll_fs/faithful/oracle/map/mll_fs.json   crates/mll_fs/oracle/map/mll_fs.json
```

- [ ] **Step 5: Verify it compiles**
```bash
cargo build
```
Expected: builds (empty modules), `Cargo.lock` created, `miniz_oxide`/`regex` fetched.

- [ ] **Step 6: Commit**
```bash
git add Cargo.toml crates/mll_fs/Cargo.toml crates/mll_fs/src crates/mll_fs/testdata crates/mll_fs/recon crates/mll_fs/oracle Cargo.lock
git commit -m "build(mll_fs): rust workspace + crate skeleton + migrated fixtures/recon"
```

### Task 2: `crc32` module

**Files:** `crates/mll_fs/src/crc32.rs`; `crates/mll_fs/tests/` (inline unit test in the module).

- [ ] **Step 1: Write the failing test** — append to `crc32.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::crc32;
    #[test]
    fn known_vector() {
        // CRC-32 of "123456789" is the canonical 0xCBF43926.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
```

- [ ] **Step 2: Run red**: `cargo test -p mll_fs crc32` → FAIL (crc32 undefined).

- [ ] **Step 3: Implement** `crc32.rs` (const table via const-fn loop):
```rust
//! Standard CRC-32 (IEEE 802.3, poly 0xEDB88320) shared by ZIP entry checksums and
//! the ZipCrypto key schedule.

const TABLE: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut n = 0usize;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[n] = c;
        n += 1;
    }
    t
};

/// Fold one byte into a running CRC the exact way PKWARE's cipher does:
/// `TABLE[(crc ^ b) & 0xff] ^ (crc >> 8)`.
#[inline]
pub fn crc32_byte(crc: u32, b: u8) -> u32 {
    TABLE[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8)
}

/// CRC-32 of a buffer (pre/post-conditioned with 0xFFFFFFFF, as ZIP stores it).
pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = crc32_byte(c, b);
    }
    c ^ 0xFFFF_FFFF
}
```

- [ ] **Step 4: Run green**: `cargo test -p mll_fs crc32` → PASS.
- [ ] **Step 5: Commit**: `git commit -am "feat(mll_fs): crc32 module (rust, TDD)"`

### Task 3: `zipcrypto` module

**Files:** `crates/mll_fs/src/zipcrypto.rs`; `crates/mll_fs/tests/zipcrypto.rs`.

- [ ] **Step 1: Failing test** — `tests/zipcrypto.rs`:
```rust
use mll_fs::zipcrypto::ZipCrypto;
#[test]
fn reference_vector() {
    // password "test", plaintext {0..7}; ciphertext from the canonical PKWARE encryptor.
    let cipher = [0xdf, 0xdf, 0x8a, 0x8c, 0xbd, 0xb0, 0xfb, 0x9c];
    let mut zc = ZipCrypto::new(b"test");
    let plain: Vec<u8> = cipher.iter().map(|&c| zc.decrypt_byte(c)).collect();
    assert_eq!(plain, vec![0, 1, 2, 3, 4, 5, 6, 7]);
}
```

- [ ] **Step 2: Run red**: `cargo test -p mll_fs --test zipcrypto` → FAIL.

- [ ] **Step 3: Implement** `zipcrypto.rs`:
```rust
//! Traditional PKWARE ("ZipCrypto") stream cipher — the encryption used by the KDR
//! `.pak` files. Three 32-bit keys, seeded from constants + the password, advanced one
//! step per decrypted plaintext byte.
use crate::crc32::crc32_byte;

pub struct ZipCrypto {
    k0: u32,
    k1: u32,
    k2: u32,
}

impl ZipCrypto {
    pub fn new(password: &[u8]) -> Self {
        let mut z = ZipCrypto { k0: 0x1234_5678, k1: 0x2345_6789, k2: 0x3456_7890 };
        for &b in password {
            z.update(b);
        }
        z
    }

    fn update(&mut self, plain: u8) {
        self.k0 = crc32_byte(self.k0, plain);
        self.k1 = self.k1.wrapping_add(self.k0 & 0xff);
        self.k1 = self.k1.wrapping_mul(134_775_813).wrapping_add(1);
        self.k2 = crc32_byte(self.k2, (self.k1 >> 24) as u8);
    }

    /// Decrypt one ciphertext byte, returning the plaintext and advancing the keys.
    pub fn decrypt_byte(&mut self, cipher: u8) -> u8 {
        let t = ((self.k2 | 2) & 0xffff) as u16;
        let ks = (t.wrapping_mul(t ^ 1) >> 8) as u8;
        let plain = cipher ^ ks;
        self.update(plain);
        plain
    }
}
```

- [ ] **Step 4: Run green**: `cargo test -p mll_fs --test zipcrypto` → PASS.
- [ ] **Step 5: Commit**: `git commit -am "feat(mll_fs): ZipCrypto decrypt (rust, TDD)"`

### Task 4: `inflate` module

**Files:** `crates/mll_fs/src/inflate.rs`; `crates/mll_fs/tests/inflate.rs`.

- [ ] **Step 1: Failing test** — `tests/inflate.rs`:
```rust
use mll_fs::inflate::inflate_raw;
#[test]
fn roundtrip() {
    let orig: Vec<u8> = "The quick brown fox jumps over the lazy dog.\n".repeat(4).into_bytes();
    // raw DEFLATE (wbits=-15) of `orig`, produced by Python zlib.
    let comp: [u8; 49] = [
        0x0b, 0xc9, 0x48, 0x55, 0x28, 0x2c, 0xcd, 0x4c, 0xce, 0x56, 0x48, 0x2a, 0xca,
        0x2f, 0xcf, 0x53, 0x48, 0xcb, 0xaf, 0x50, 0xc8, 0x2a, 0xcd, 0x2d, 0x28, 0x56,
        0xc8, 0x2f, 0x4b, 0x2d, 0x52, 0x28, 0x01, 0x4a, 0xe7, 0x24, 0x56, 0x55, 0x2a,
        0xa4, 0xe4, 0xa7, 0xeb, 0x71, 0x85, 0x0c, 0x0e, 0xc5, 0x00];
    let out = inflate_raw(&comp, orig.len()).unwrap();
    assert_eq!(out, orig);
}
```

- [ ] **Step 2: Run red** → FAIL.

- [ ] **Step 3: Implement** `inflate.rs`:
```rust
//! Raw DEFLATE decode (ZIP method 8, no zlib/gzip wrapper) via `miniz_oxide`. DEFLATE
//! decompression is deterministic, so the output is byte-identical to the original
//! engine's zlib inflate.
use miniz_oxide::inflate::decompress_to_vec;

/// Inflate a raw DEFLATE stream. `expected_out` is the entry's uncompressed size (used to
/// validate the result). Returns an error string on malformed input or a size mismatch.
pub fn inflate_raw(data: &[u8], expected_out: usize) -> Result<Vec<u8>, String> {
    if expected_out == 0 {
        return Ok(Vec::new());
    }
    let out = decompress_to_vec(data).map_err(|e| format!("inflate: {e:?}"))?;
    if out.len() != expected_out {
        return Err(format!("inflate: size mismatch (got {}, want {expected_out})", out.len()));
    }
    Ok(out)
}
```

- [ ] **Step 4: Run green** → PASS. (If `decompress_to_vec` name differs in the pinned `miniz_oxide`, check `cargo doc -p miniz_oxide --open` for the raw-deflate `decompress_to_vec*` fn; it takes a raw stream when the `_zlib` suffix is absent.)
- [ ] **Step 5: Commit**: `git commit -am "feat(mll_fs): raw inflate via miniz_oxide (rust, TDD)"`

### Task 5: `zip_archive` module

**Files:** `crates/mll_fs/src/zip_archive.rs`; `crates/mll_fs/tests/zip_archive.rs`.

- [ ] **Step 1: Failing test** — `tests/zip_archive.rs` (reads `testdata/tiny.zip`: 3 entries — `dir/` (stored dir), `dir/a.txt` (5B, method 8), `b.bin` (30B, method 8)):
```rust
use mll_fs::zip_archive::parse_central_directory;
#[test]
fn tiny_zip() {
    let img = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/tiny.zip")).unwrap();
    let e = parse_central_directory(&img).unwrap();
    assert_eq!(e.len(), 3);
    assert!(e[0].name == "dir/" && e[0].is_dir());
    assert!(e[1].name == "dir/a.txt" && e[1].uncomp_size == 5 && e[1].method == 8);
    assert!(e[2].name == "b.bin" && e[2].uncomp_size == 30 && e[2].method == 8);
}
```

- [ ] **Step 2: Run red** → FAIL.

- [ ] **Step 3: Implement** `zip_archive.rs`:
```rust
//! Parse a ZIP central directory into an entry table (EOCD scan + central-dir walk).

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,           // as stored (forward slashes; dirs end with '/')
    pub method: u16,            // 0 = stored, 8 = deflate
    pub flags: u16,             // bit 0 => ZipCrypto-encrypted, bit 3 => data descriptor
    pub crc32: u32,
    pub comp_size: u32,
    pub uncomp_size: u32,
    pub dos_time: u16,
    pub dos_date: u16,
    pub local_header_offset: u32,
}

impl ZipEntry {
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
    pub fn encrypted(&self) -> bool {
        self.flags & 0x1 != 0
    }
    pub fn has_data_descriptor(&self) -> bool {
        self.flags & 0x8 != 0
    }
}

fn rd16(b: &[u8], p: usize) -> u16 {
    u16::from_le_bytes([b[p], b[p + 1]])
}
fn rd32(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]])
}

const EOCD_SIG: u32 = 0x0605_4b50;
const CEN_SIG: u32 = 0x0201_4b50;

pub fn parse_central_directory(zip: &[u8]) -> Result<Vec<ZipEntry>, String> {
    let size = zip.len();
    if size < 22 {
        return Err("zip: too small for EOCD".into());
    }
    // Scan backwards for the EOCD signature; require the recorded comment length to reach
    // exactly the end (disambiguates a signature that appears inside a comment).
    let max_back = size.min(22 + 0xFFFF);
    let mut eocd = None;
    let mut back = 22;
    while back <= max_back {
        let pos = size - back;
        if rd32(zip, pos) == EOCD_SIG {
            let comment_len = rd16(zip, pos + 20) as usize;
            if pos + 22 + comment_len == size {
                eocd = Some(pos);
                break;
            }
        }
        back += 1;
    }
    let eocd = eocd.ok_or("zip: End-Of-Central-Directory not found")?;

    let total = rd16(zip, eocd + 10) as usize;
    let cd_size = rd32(zip, eocd + 12) as usize;
    let cd_start = rd32(zip, eocd + 16) as usize;
    let cd_end = cd_start.checked_add(cd_size).ok_or("zip: bad cd size")?;
    if cd_end > size {
        return Err("zip: central directory out of bounds".into());
    }

    let mut entries = Vec::with_capacity(total);
    let mut p = cd_start;
    for _ in 0..total {
        if p + 46 > cd_end {
            return Err("zip: truncated central header".into());
        }
        if rd32(zip, p) != CEN_SIG {
            return Err("zip: bad central signature".into());
        }
        let flags = rd16(zip, p + 8);
        let method = rd16(zip, p + 10);
        let dos_time = rd16(zip, p + 12);
        let dos_date = rd16(zip, p + 14);
        let crc32 = rd32(zip, p + 16);
        let comp_size = rd32(zip, p + 20);
        let uncomp_size = rd32(zip, p + 24);
        let name_len = rd16(zip, p + 28) as usize;
        let extra_len = rd16(zip, p + 30) as usize;
        let cmt_len = rd16(zip, p + 32) as usize;
        let local_header_offset = rd32(zip, p + 42);
        let name_off = p + 46;
        if name_off + name_len > cd_end {
            return Err("zip: name out of bounds".into());
        }
        let name = String::from_utf8_lossy(&zip[name_off..name_off + name_len]).into_owned();
        entries.push(ZipEntry {
            name, method, flags, crc32, comp_size, uncomp_size,
            dos_time, dos_date, local_header_offset,
        });
        p = name_off + name_len + extra_len + cmt_len;
    }
    Ok(entries)
}
```

- [ ] **Step 4: Run green** → PASS. **Step 5: Commit**: `git commit -am "feat(mll_fs): zip central-directory parse (rust, TDD)"`

### Task 6: `pak` read path

**Files:** `crates/mll_fs/src/pak.rs`; `crates/mll_fs/tests/pak_read.rs`.

- [ ] **Step 1: Failing test** — `tests/pak_read.rs` (uses committed `testdata/enc_tiny.pak`, password `pw123`: `f.txt` = `"hello mll_fs\n"` stored+encrypted; `big.txt` = `"paradise cracked "*400` deflate+encrypted):
```rust
use mll_fs::pak::PakReader;
const PAK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/enc_tiny.pak");

#[test]
fn read_encrypted_pak() {
    let pak = PakReader::open_file(PAK, "pw123").unwrap();
    assert!(pak.file_exists("f.txt"));
    assert!(!pak.file_exists("nope.txt"));
    assert_eq!(pak.file_size("f.txt"), Some(13));
    assert_eq!(pak.read("f.txt").unwrap(), b"hello mll_fs\n");
    let big = "paradise cracked ".repeat(400).into_bytes();
    assert_eq!(pak.read("big.txt").unwrap(), big);
}

#[test]
fn wrong_password_rejected() {
    let pak = PakReader::open_file(PAK, "wrongpw").unwrap();
    assert!(pak.read("f.txt").is_err());
}
```

- [ ] **Step 2: Run red** → FAIL.

- [ ] **Step 3: Implement** `pak.rs`:
```rust
//! `zip_sub_fs` read path: open a `.pak`, and read entries (decrypt + inflate + CRC verify).
use crate::crc32::crc32;
use crate::inflate::inflate_raw;
use crate::zip_archive::{parse_central_directory, ZipEntry};
use crate::zipcrypto::ZipCrypto;
use std::collections::HashMap;

const LOCAL_SIG: u32 = 0x0403_4b50;
const ENC_HEADER: usize = 12;

fn rd16(b: &[u8], p: usize) -> u16 {
    u16::from_le_bytes([b[p], b[p + 1]])
}
fn rd32(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]])
}

pub struct PakReader {
    image: Vec<u8>,
    password: String,
    entries: Vec<ZipEntry>,
    index: HashMap<String, usize>,
}

impl PakReader {
    pub fn new(image: Vec<u8>, password: impl Into<String>) -> Result<Self, String> {
        let entries = parse_central_directory(&image)?;
        let index = entries.iter().enumerate().map(|(i, e)| (e.name.clone(), i)).collect();
        Ok(PakReader { image, password: password.into(), entries, index })
    }

    pub fn open_file(path: &str, password: &str) -> Result<Self, String> {
        let image = std::fs::read(path).map_err(|e| format!("pak: cannot read {path}: {e}"))?;
        Self::new(image, password)
    }

    pub fn entries(&self) -> &[ZipEntry] {
        &self.entries
    }

    fn find(&self, name: &str) -> Option<&ZipEntry> {
        self.index.get(name).map(|&i| &self.entries[i])
    }

    pub fn file_exists(&self, name: &str) -> bool {
        self.find(name).is_some_and(|e| !e.is_dir())
    }

    pub fn file_size(&self, name: &str) -> Option<u32> {
        self.find(name).filter(|e| !e.is_dir()).map(|e| e.uncomp_size)
    }

    /// Read one entry: decrypt (if encrypted) + inflate (if method 8) + CRC-32 verify.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let e = self.find(name).ok_or_else(|| format!("pak: entry not found: {name}"))?;
        if e.is_dir() {
            return Err(format!("pak: is a directory: {name}"));
        }
        let lh = e.local_header_offset as usize;
        if lh + 30 > self.image.len() {
            return Err("pak: local header out of bounds".into());
        }
        if rd32(&self.image, lh) != LOCAL_SIG {
            return Err(format!("pak: bad local header signature: {name}"));
        }
        let l_name = rd16(&self.image, lh + 26) as usize;
        let l_extra = rd16(&self.image, lh + 28) as usize;
        let data_off = lh + 30 + l_name + l_extra;
        let data_len = e.comp_size as usize;
        if data_off + data_len > self.image.len() {
            return Err(format!("pak: file data out of bounds: {name}"));
        }
        let src = &self.image[data_off..data_off + data_len];

        // Decrypt if needed: first 12 bytes are the encryption header; its last byte must
        // equal the password-check byte.
        let plain_storage;
        let comp: &[u8] = if e.encrypted() {
            if data_len < ENC_HEADER {
                return Err(format!("pak: encrypted data too short: {name}"));
            }
            let mut zc = ZipCrypto::new(self.password.as_bytes());
            let mut hdr = [0u8; ENC_HEADER];
            for (i, h) in hdr.iter_mut().enumerate() {
                *h = zc.decrypt_byte(src[i]);
            }
            let check = if e.has_data_descriptor() {
                (e.dos_time >> 8) as u8
            } else {
                (e.crc32 >> 24) as u8
            };
            if hdr[ENC_HEADER - 1] != check {
                return Err(format!("pak: wrong password / bad header for: {name}"));
            }
            let mut out = Vec::with_capacity(data_len - ENC_HEADER);
            for &b in &src[ENC_HEADER..] {
                out.push(zc.decrypt_byte(b));
            }
            plain_storage = out;
            &plain_storage
        } else {
            src
        };

        let out = match e.method {
            0 => comp.to_vec(),
            8 => inflate_raw(comp, e.uncomp_size as usize)?,
            m => return Err(format!("pak: unknown compression method {m} for: {name}")),
        };
        if out.len() != e.uncomp_size as usize {
            return Err(format!("pak: size mismatch for: {name}"));
        }
        if crc32(&out) != e.crc32 {
            return Err(format!("pak: CRC-32 mismatch for: {name}"));
        }
        Ok(out)
    }
}
```

- [ ] **Step 4: Run green**: `cargo test -p mll_fs --test pak_read` → PASS (both tests).
- [ ] **Step 5: Commit**: `git commit -am "feat(mll_fs): pak read path — decrypt+inflate+CRC (rust, TDD)"`

### Task 7: byte-exact oracle vs `Data_unpacked/`

**Files:** `crates/mll_fs/tests/data_unpacked_oracle.rs`.

This is the milestone: our Rust reader must reproduce `Data_unpacked/` byte-for-byte.

- [ ] **Step 1: Write the oracle test** — `tests/data_unpacked_oracle.rs`:
```rust
//! PRIMARY differential oracle (byte-exact ground truth): read every non-dir entry of a
//! real .pak with our PakReader and byte-compare to Data_unpacked/<pak>/<entry>.
//! Env-gated so the suite stays green where the game isn't mounted.
use mll_fs::pak::PakReader;
use std::path::PathBuf;

fn env_or(key: &str, dflt: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| dflt.to_string())
}

#[test]
fn kdr_scripts_byte_exact() {
    let pak_dir = env_or("KDR_PAK_DIR", "/Volumes/T7/Games/ParadiseCrackedRemaster/Data");
    let unp_dir = env_or("KDR_UNPACKED_DIR", "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked");
    let pw = env_or("KDR_PAK_PASSWORD", "[removed]*******************");

    let pak = PathBuf::from(&pak_dir).join("kdr_scripts.pak");
    let root = PathBuf::from(&unp_dir).join("kdr_scripts");
    if !pak.exists() || !root.is_dir() {
        eprintln!("skipped: paks unavailable ({}, {})", pak.display(), root.display());
        return; // env-gated skip: absent game data is not a failure
    }

    let reader = PakReader::open_file(pak.to_str().unwrap(), &pw).unwrap();
    let mut checked = 0usize;
    let mut fails = 0usize;
    for e in reader.entries() {
        if e.is_dir() {
            continue;
        }
        checked += 1;
        let got = match reader.read(&e.name) {
            Ok(b) => b,
            Err(err) => { eprintln!("READ-FAIL {}: {err}", e.name); fails += 1; continue; }
        };
        let want_path = root.join(&e.name);
        if !want_path.exists() {
            eprintln!("MISSING unpacked: {}", e.name);
            fails += 1;
            continue;
        }
        let want = std::fs::read(&want_path).unwrap();
        if got != want {
            let off = got.iter().zip(&want).position(|(a, b)| a != b).unwrap_or(got.len().min(want.len()));
            eprintln!("MISMATCH {}: got {} B want {} B, first diff @ {off}", e.name, got.len(), want.len());
            fails += 1;
        }
    }
    eprintln!("data_unpacked oracle: {}/{} entries matched", checked - fails, checked);
    assert_eq!(fails, 0, "{fails} mismatches");
    assert!(checked > 0, "no entries checked");
}
```

- [ ] **Step 2: Run** (T7 mounted): `cargo test -p mll_fs --test data_unpacked_oracle -- --nocapture`
Expected: `data_unpacked oracle: 203/203 entries matched`, test PASS.

- [ ] **Step 3: Sabotage-check** (prove it can fail): temporarily point at a corrupted tree and confirm the test FAILS.
```bash
mkdir -p /tmp/sab/kdr_scripts/Scripts/acts
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/acts/ann.act" /tmp/sab/kdr_scripts/Scripts/acts/ann.act
printf 'X' | dd of=/tmp/sab/kdr_scripts/Scripts/acts/ann.act bs=1 seek=5 count=1 conv=notrunc
KDR_UNPACKED_DIR=/tmp/sab cargo test -p mll_fs --test data_unpacked_oracle -- --nocapture   # expect FAIL (MISMATCH ann.act)
rm -rf /tmp/sab
```
Expected: reports `MISMATCH .../ann.act ... first diff @ 5` and the test fails. (Confirms it isn't a false pass.)

- [ ] **Step 4: Commit**: `git commit -am "test(mll_fs): byte-exact oracle vs Data_unpacked (rust) — 203/203"`

### Task 8: `fs_path` (normalization + component iterator)

**Files:** `crates/mll_fs/src/fs_path.rs`; `crates/mll_fs/tests/fs_path.rs`.

- [ ] **Step 1: Failing test** — `tests/fs_path.rs` (cases from `recon/RECON.md`):
```rust
use mll_fs::FsPath;
fn parts(raw: &str) -> Vec<String> {
    FsPath::new(raw).components().map(|s| s.to_string()).collect()
}
#[test]
fn normalization() {
    assert_eq!(parts("Scripts\\Acts\\ann.act"), ["scripts", "acts", "ann.act"]);
    assert_eq!(parts("/Pictures/Interface/"), ["pictures", "interface"]);
    assert_eq!(parts("a/b/c"), ["a", "b", "c"]);
    assert_eq!(parts("SINGLE"), ["single"]);
    assert!(parts("").is_empty());
    assert!(parts("/").is_empty());
    assert_eq!(FsPath::new("MixEd\\Slash/Style").to_str(), "mixed/slash/style");
    assert_eq!(FsPath::new("a/b/c").len(), 3);
}
```

- [ ] **Step 2: Run red** → FAIL.

- [ ] **Step 3: Implement** `fs_path.rs`:
```rust
//! `fs_path`: a path normalized into '/'-separated components. Rules (from
//! `recon/RECON.md`, fs_path::analyzeRawData): lowercase (ASCII/C-locale), '\\'->'/',
//! strip one leading '/', strip one trailing '/', split on '/'. No '.'/'..' collapsing.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FsPath {
    parts: Vec<String>,
}

impl FsPath {
    pub fn new(raw: &str) -> Self {
        let mut s: Vec<u8> = raw.bytes().collect();
        for b in &mut s {
            if b.is_ascii_uppercase() {
                *b += 32; // lowercase ASCII; bytes >= 0x80 (CP1251) left as-is, matching the C locale
            }
            if *b == b'\\' {
                *b = b'/';
            }
        }
        let mut start = 0;
        let mut end = s.len();
        if start < end && s[start] == b'/' {
            start += 1; // strip one leading '/'
        }
        if end > start && s[end - 1] == b'/' {
            end -= 1; // strip one trailing '/'
        }
        let body = &s[start..end];
        let parts = if body.is_empty() {
            Vec::new()
        } else {
            body.split(|&b| b == b'/')
                .map(|seg| String::from_utf8_lossy(seg).into_owned())
                .collect()
        };
        FsPath { parts }
    }

    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().map(String::as_str)
    }
    pub fn len(&self) -> usize {
        self.parts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }
    pub fn to_str(&self) -> String {
        self.parts.join("/")
    }
    pub fn front(&self) -> Option<&str> {
        self.parts.first().map(String::as_str)
    }
    pub fn back(&self) -> Option<&str> {
        self.parts.last().map(String::as_str)
    }
    pub fn pop_front(&mut self) {
        if !self.parts.is_empty() {
            self.parts.remove(0);
        }
    }
    pub fn pop_back(&mut self) {
        self.parts.pop();
    }
    pub fn clear(&mut self) {
        self.parts.clear();
    }
}
```

- [ ] **Step 4: Run green** → PASS. **Step 5: Commit**: `git commit -am "feat(mll_fs): fs_path normalization + components (rust, TDD)"`

### Task 9: `mask` (DOS mask → regex)

**Files:** `crates/mll_fs/src/mask.rs`; `crates/mll_fs/tests/mask.rs`.

- [ ] **Step 1: Failing test** — `tests/mask.rs`:
```rust
use mll_fs::Mask;
fn m(mask: &str, name: &str) -> bool {
    Mask::new(mask).matches(name)
}
#[test]
fn glob() {
    assert!(m("*.act", "ann.act"));
    assert!(!m("*.act", "ann.seng"));
    assert!(!m("*.act", "act"));          // '*' is one-or-more of the class
    assert!(m("?.act", "a.act"));
    assert!(!m("?.act", "ab.act"));
    assert!(m("weapon_*.txt", "weapon_ak47.txt"));
    assert!(!m("*.txt", "dir/a.txt"));    // class excludes '/', no crossing
    assert!(m("ann.act", "ann.act"));
    assert!(!m("ann.act", "annxact"));    // '.' escaped -> literal dot
    assert!(Mask::new("*.act").is_valid());
}
```

- [ ] **Step 2: Run red** → FAIL.

- [ ] **Step 3: Implement** `mask.rs`:
```rust
//! `mask_regex`: a DOS-style file mask ('*','?') matched against a name. Translation
//! (from `recon/RECON.md`): escape metachars `[ ] \ + { } | ^ . - $`; a run of one-or-more
//! '*' -> the class below; a single '?' -> one of that class. The class excludes '/'.
use regex::Regex;

// Valid verbatim inside a regex bracket expression ('^' mid-class, '-' last -> literal).
const WILD_CLASS: &str = r"[a-zA-Z0-9_`~!@#$%^&.{}() -]";

fn is_escaped(c: char) -> bool {
    matches!(c, '[' | ']' | '\\' | '+' | '{' | '}' | '|' | '^' | '.' | '-' | '$')
}

pub struct Mask {
    regex: Option<Regex>,   // None if the translated pattern didn't compile
}

impl Mask {
    pub fn new(mask: &str) -> Self {
        let mut re = String::new();
        let chars: Vec<char> = mask.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '*' {
                re.push_str(WILD_CLASS);
                re.push('*');
                while i < chars.len() && chars[i] == '*' {
                    i += 1;
                }
            } else if c == '?' {
                re.push_str(WILD_CLASS);
                i += 1;
            } else {
                if is_escaped(c) {
                    re.push('\\');
                }
                re.push(c);
                i += 1;
            }
        }
        // Anchor for a full-name match.
        let anchored = format!("^(?:{re})$");
        Mask { regex: Regex::new(&anchored).ok() }
    }

    pub fn is_valid(&self) -> bool {
        self.regex.is_some()
    }

    pub fn matches(&self, name: &str) -> bool {
        self.regex.as_ref().is_some_and(|r| r.is_match(name))
    }
}
```

- [ ] **Step 4: Run green** → PASS. **Step 5: Commit**: `git commit -am "feat(mll_fs): mask (DOS mask -> regex) (rust, TDD)"`

### Task 10: Port ledger + README

**Files:** `crates/mll_fs/oracle/portmap.json`; `crates/mll_fs/README.md`.

- [ ] **Step 1: Seed `oracle/portmap.json`** with the read-path exports mapped to our Rust symbols (status `done`), and stub the not-yet-ported classes as `todo` (so it's a live completeness checklist). Example entries:
```json
{
  "module": "mll_fs",
  "source_of_truth": "this file — mangled export -> our rust symbol -> oracle -> status",
  "exports": [
    { "mangled": "?r_open_file@zip_sub_fs@fs@mll@@UBE?AV?$auto_ptr@V?$basic_istream@DV?$char_traits@D@_STL@@@_STL@@@_STL@@ABVfs_path@23@_N@Z",
      "demangled": "zip_sub_fs::r_open_file(const fs_path&, bool) -> auto_ptr<istream>",
      "rva": "0xFF30",
      "ours": "mll_fs::pak::PakReader::read (crates/mll_fs/src/pak.rs)",
      "call_note": "args fs_path(name)+bool -> &str; returns Vec<u8> (caller's istream::read -> read from the Vec)",
      "oracle": "data_unpacked_oracle", "status": "done" },
    { "mangled": "?file_size@zip_sub_fs@fs@mll@@UBEIABVfs_path@23@@Z",
      "demangled": "zip_sub_fs::file_size(const fs_path&) -> unsigned",
      "rva": "0xFCF0", "ours": "mll_fs::pak::PakReader::file_size", "oracle": "pak_read", "status": "done" },
    { "mangled": "?file_exists@zip_sub_fs@fs@mll@@UBE_NABVfs_path@23@@Z",
      "demangled": "zip_sub_fs::file_exists(const fs_path&) -> bool",
      "rva": "0xFC70", "ours": "mll_fs::pak::PakReader::file_exists", "oracle": "pak_read", "status": "done" },
    { "mangled": "??0fs_path@fs@mll@@QAE@PBD@Z",
      "demangled": "fs_path::fs_path(const char*)", "rva": "0x49C0",
      "ours": "mll_fs::FsPath::new", "oracle": "fs_path", "status": "done" },
    { "mangled": "?is_valid@mask_regex@fs@mll@@QAE_N...",
      "demangled": "mask_regex::is_valid(const basic_string&) -> bool", "rva": "0x8F30",
      "ours": "mll_fs::Mask::is_valid", "oracle": "mask", "status": "done" }
  ],
  "todo_classes": ["hdd_sub_fs", "file_id", "cache", "fs_guider", "system", "iterators", "zip_sub_fs::write/date/iter"]
}
```
(Fill every read-path export the crate now covers; leave the rest under `todo_classes` for Plans 2–4.)

- [ ] **Step 2: Write `crates/mll_fs/README.md`** — what mll_fs is; layout; `cargo test`/`cargo build`; the oracle story (byte-exact vs `Data_unpacked/` + deferred direct-call); the ledger as source of truth; "Not yet ported" = the `todo_classes` (Plans 2–4).

- [ ] **Step 3: Commit**: `git commit -am "docs(mll_fs): port ledger (read-path exports) + crate README"`

### Task 11: Remove the C++ pass + full green + HANDOFF

**Files:** delete `mll_fs/` (C++); update `HANDOFF.md`.

- [ ] **Step 1: Remove the C++ tree** (assets already migrated in Task 1):
```bash
git rm -r mll_fs/faithful mll_fs/recon
# if mll_fs/ is now empty, it's gone; verify nothing else references it
grep -rn "mll_fs/faithful" --include=*.md . || echo "no dangling refs"
```

- [ ] **Step 2: Full green run**:
```bash
cargo test                 # all mll_fs tests
cargo fmt --check && cargo clippy -- -D warnings   # style + lint clean
KDR_PAK_DIR=... cargo test -p mll_fs --test data_unpacked_oracle -- --nocapture   # 203/203 with T7
```
Expected: all tests pass; `data_unpacked_oracle` = 203/203; fmt/clippy clean.

- [ ] **Step 3: Update `HANDOFF.md`** — mll_fs is now Rust (read path done); the C++ pass is removed; the full port is Rust per the spec; next = Plan 2 (`hdd_sub_fs`/`file_id`/`system`). Point at `crates/mll_fs/oracle/portmap.json` as the correspondence source of truth.

- [ ] **Step 4:** `superpowers:verification-before-completion`, then `superpowers:finishing-a-development-branch`.

- [ ] **Step 5: Commit**: `git commit -am "chore(mll_fs): remove C++ first pass; rust read path is canonical"`

---

## Roadmap — follow-on plans (same spec, same crate)

Each is its own plan (own TDD tasks), extending `crates/mll_fs` and the ledger to `status:"done"` for its classes:

- **Plan 2 — VFS surface:** `hdd_sub_fs` (disk FS, oracle = a real temp dir) + `file_id` (identity/metadata) + `system` (mounts/`SubFs` trait) + iterators (`new_iterator`, directory listing).
- **Plan 3 — write + internals:** `zip_sub_fs` write (`w_open_file`: deflate + encrypt, oracle = round-trip + cross-read with the original) + `cache` + `fs_guider` (each preceded by an idalib recon task, since their behavior isn't yet decompiled).
- **Plan 4 — direct-call oracle:** the wine harness driving the ORIGINAL `mll_fs.dll` (thiscall + STLport args) → goldens → `direct_call_replay` test, to pin iteration order and `fs_path`/`mask` edges (RECON.md open questions). Then the ledger is 131/131 `done` and `mll_fs` is complete.

---

## Self-Review

**Spec coverage:** Plan 1 delivers spec §5–§6 read-path portion + §9 migration/removal + §7 (portmap for covered exports) + §8 (read-path verification) + §4 (pure safe Rust, pure-Rust deps). The remaining spec §7 classes are the Roadmap plans (explicitly deferred, not dropped).

**Placeholder scan:** every code step contains complete Rust. `portmap.json` (Task 10) fills real read-path rows; `todo_classes` is an explicit, honest deferral list, not a placeholder. No "implement later" in code.

**Type consistency:** `PakReader` (`new`/`open_file`/`read`/`file_exists`/`file_size`/`entries`), `ZipEntry` (fields used in pak.rs match zip_archive.rs), `FsPath` (`new`/`components`/`to_str`/`len`), `Mask` (`new`/`matches`/`is_valid`), `inflate_raw(data, expected_out)`, `crc32`/`crc32_byte`, `parse_central_directory` — names consistent across tasks. Test data (cipher vector, inflate bytes, tiny.zip 3 entries, enc_tiny.pak `f.txt`/`big.txt`) matches the committed fixtures.

**Risks:** `miniz_oxide::inflate::decompress_to_vec` raw-vs-zlib variant — Task 4 notes verifying the exact fn name against `cargo doc`. `regex` full-match anchoring in `mask.rs` uses `^(?:...)$`. The oracle is env-gated + sabotage-checked (Task 7) so it can't false-pass or false-fail on absent data.
