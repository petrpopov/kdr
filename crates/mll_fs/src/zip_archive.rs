//! Parse a ZIP central directory into an entry table (EOCD scan + central-dir walk).

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String, // as stored (forward slashes; dirs end with '/')
    pub method: u16,  // 0 = stored, 8 = deflate
    pub flags: u16,   // bit 0 => ZipCrypto-encrypted, bit 3 => data descriptor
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

/// Parse the central directory of an in-memory ZIP image. Returns an error if the EOCD is
/// missing or a central-directory record is malformed / out of bounds.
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
    parse_central_directory_slice(zip, cd_start, cd_end, total)
}

/// Walk `total` central-directory records over `bytes[cd_start..cd_end]` — the record walk
/// shared by the full-image parse and the file-backed reader, which hands in the central
/// directory slice it read from the archive tail.
pub fn parse_central_directory_slice(
    bytes: &[u8],
    cd_start: usize,
    cd_end: usize,
    total: usize,
) -> Result<Vec<ZipEntry>, String> {
    let mut entries = Vec::with_capacity(total);
    let mut p = cd_start;
    for _ in 0..total {
        if p + 46 > cd_end {
            return Err("zip: truncated central header".into());
        }
        if rd32(bytes, p) != CEN_SIG {
            return Err("zip: bad central signature".into());
        }
        let flags = rd16(bytes, p + 8);
        let method = rd16(bytes, p + 10);
        let dos_time = rd16(bytes, p + 12);
        let dos_date = rd16(bytes, p + 14);
        let crc32 = rd32(bytes, p + 16);
        let comp_size = rd32(bytes, p + 20);
        let uncomp_size = rd32(bytes, p + 24);
        let name_len = rd16(bytes, p + 28) as usize;
        let extra_len = rd16(bytes, p + 30) as usize;
        let cmt_len = rd16(bytes, p + 32) as usize;
        let local_header_offset = rd32(bytes, p + 42);
        let name_off = p + 46;
        if name_off + name_len > cd_end {
            return Err("zip: name out of bounds".into());
        }
        let name = String::from_utf8_lossy(&bytes[name_off..name_off + name_len]).into_owned();
        entries.push(ZipEntry {
            name,
            method,
            flags,
            crc32,
            comp_size,
            uncomp_size,
            dos_time,
            dos_date,
            local_header_offset,
        });
        p = name_off + name_len + extra_len + cmt_len;
    }
    Ok(entries)
}
