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
    /// Parse the central directory of an in-memory archive.
    pub fn new(image: Vec<u8>, password: impl Into<String>) -> Result<Self, String> {
        let entries = parse_central_directory(&image)?;
        let index = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name.clone(), i))
            .collect();
        Ok(PakReader {
            image,
            password: password.into(),
            entries,
            index,
        })
    }

    /// Load a `.pak` from disk.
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
}
