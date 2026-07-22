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
    source: String, // pak path (for disk_path()); "" for in-memory
    entries: Vec<ZipEntry>,
    index: HashMap<String, usize>, // exact stored name -> idx (for byte-exact reads)
    ci_index: HashMap<String, usize>, // lowercased name -> idx (for fs_path-keyed lookups)
}

impl PakReader {
    /// Parse the central directory of an in-memory archive.
    pub fn new(image: Vec<u8>, password: impl Into<String>) -> Result<Self, String> {
        let entries = parse_central_directory(&image)?;
        let index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name.clone(), i))
            .collect();
        // Entry names are stored mixed-case but fs_path lowercases, so keep a
        // lowercased index for path-keyed queries (the original's lookup is case-insensitive).
        let ci_index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name.to_ascii_lowercase(), i))
            .collect();
        Ok(PakReader {
            image,
            password: password.into(),
            source: String::new(),
            entries,
            index,
            ci_index,
        })
    }

    /// Load a `.pak` from disk.
    pub fn open_file(path: &str, password: &str) -> Result<Self, String> {
        let image = std::fs::read(path).map_err(|e| format!("pak: cannot read {path}: {e}"))?;
        let mut pak = Self::new(image, password)?;
        pak.source = path.to_string();
        Ok(pak)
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
        self.find(name)
            .filter(|e| !e.is_dir())
            .map(|e| e.uncomp_size)
    }

    /// Read one entry: decrypt (if encrypted) + inflate (if method 8) + CRC-32 verify.
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let e = self
            .find(name)
            .ok_or_else(|| format!("pak: entry not found: {name}"))?;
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

        // Decrypt if needed: the first 12 bytes are the encryption header; its last byte
        // must equal the password-check byte.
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

    // fs_path-keyed (case-insensitive) lookup of a stored entry index.
    fn find_ci(&self, path: &crate::fs_path::FsPath) -> Option<&ZipEntry> {
        self.ci_index.get(&path.to_str()).map(|&i| &self.entries[i])
    }

    /// A stored FILE entry named exactly by this (normalized) path, if any.
    fn file_entry(&self, path: &crate::fs_path::FsPath) -> Option<&ZipEntry> {
        self.find_ci(path).filter(|e| !e.is_dir())
    }

    /// A stored DIRECTORY entry for this path. The original stores directories with a trailing
    /// '/' ("Scripts/") and looks them up by exact (case-insensitive) name — no prefix guessing
    /// — so `path` names a directory iff `path + "/"` is a stored dir entry. The archive root
    /// (empty path) is not itself an entry. Confirmed against the original DLL (direct-call oracle:
    /// `zip` goldens — "Scripts"→dir, "Scr"/"scripts/camera"→neither).
    fn dir_entry(&self, path: &crate::fs_path::FsPath) -> Option<&ZipEntry> {
        if path.is_empty() {
            return None;
        }
        let key = format!("{}/", path.to_str());
        self.ci_index
            .get(&key)
            .map(|&i| &self.entries[i])
            .filter(|e| e.is_dir())
    }
}

/// Convert a DOS date/time pair to a unix timestamp (seconds). Howard Hinnant's civil-days
/// algorithm; used so `SubFs::date` has the same (unix) meaning as the disk fs.
fn dos_to_unix(date: u16, time: u16) -> i64 {
    let day = (date & 0x1f) as i64;
    let month = ((date >> 5) & 0xf) as i64;
    let year = ((date >> 9) & 0x7f) as i64 + 1980;
    let sec = ((time & 0x1f) as i64) * 2;
    let min = ((time >> 5) & 0x3f) as i64;
    let hour = ((time >> 11) & 0x1f) as i64;
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days * 86400 + hour * 3600 + min * 60 + sec
}

/// `zip_sub_fs` is a READ-ONLY mount: reads work; any write/delete/make_dir throws the
/// original's `fs_zip_restrictions` error. Iteration is central-directory order.
impl crate::sub_fs::SubFs for PakReader {
    /// A path "exists" if it names a stored file OR a stored directory (the original's
    /// `file_exists` returns true for directories too — confirmed by the direct-call oracle).
    fn file_exists(&self, path: &crate::fs_path::FsPath) -> bool {
        self.file_entry(path).is_some() || self.dir_entry(path).is_some()
    }
    /// Size of the named file; directories and missing paths report 0 (the original returns 0
    /// for a directory).
    fn file_size(&self, path: &crate::fs_path::FsPath) -> Option<u64> {
        self.file_entry(path).map(|e| e.uncomp_size as u64)
    }
    fn is_dir(&self, path: &crate::fs_path::FsPath) -> bool {
        self.dir_entry(path).is_some()
    }
    fn is_readonly(&self, _path: &crate::fs_path::FsPath) -> bool {
        true
    }
    /// Modification time (unix seconds, UTC) of the file or directory entry; 0 if absent.
    /// NOTE: the original interprets the entry's DOS date/time as *local* time, so its value is
    /// host-timezone-dependent; we deliberately use a deterministic UTC interpretation (see
    /// `oracle/KNOWN_DIVERGENCES.md`).
    fn date(&self, path: &crate::fs_path::FsPath) -> i64 {
        self.file_entry(path)
            .or_else(|| self.dir_entry(path))
            .map_or(0, |e| dos_to_unix(e.dos_date, e.dos_time))
    }
    fn read(&self, path: &crate::fs_path::FsPath) -> Result<Vec<u8>, String> {
        let name = self
            .file_entry(path)
            .ok_or_else(|| format!("pak: entry not found: {}", path.to_str()))?
            .name
            .clone();
        self.read(&name)
    }
    fn write(
        &self,
        _path: &crate::fs_path::FsPath,
        _append: bool,
    ) -> Result<Box<dyn std::io::Write>, String> {
        Err("fs: can't write into archive".into())
    }
    fn make_dir(&self, _path: &crate::fs_path::FsPath) -> Result<(), String> {
        Err("fs: can't create dir in archive".into())
    }
    fn delete_file(&self, _path: &crate::fs_path::FsPath) -> Result<(), String> {
        Err("fs: can't delete file in archive".into())
    }
    fn list(&self, dir: &crate::fs_path::FsPath) -> Vec<String> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{}/", dir.to_str())
        };
        let mut out = Vec::new();
        for e in &self.entries {
            let lname = e.name.to_ascii_lowercase();
            if !lname.starts_with(&prefix) {
                continue;
            }
            let rem_orig = &e.name[prefix.len()..];
            let rem = rem_orig.strip_suffix('/').unwrap_or(rem_orig);
            if !rem.is_empty() && !rem.contains('/') {
                out.push(rem.to_string()); // immediate child, central-directory order
            }
        }
        out
    }
    fn disk_path(&self) -> String {
        self.source.clone()
    }
    fn system_readonly(&self) -> bool {
        true
    }
}
