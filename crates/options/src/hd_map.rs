//! Общий формат строки описи адресного HD-пака: CRC32 оригинала, его имя, SHA-256 результата.
pub const MANIFEST: &str = "hd_manifest.txt";

pub struct Entry<'a> {
    pub crc: u32,
    pub original: &'a str,
    pub logical: String,
    pub object: String,
}

#[must_use]
pub fn parse(line: &str) -> Option<Entry<'_>> {
    let (crc, rest) = line.split_once('\t')?;
    let (original, hash) = rest.split_once('\t')?;
    if crc.len() != 8
        || !crc.bytes().all(|c| c.is_ascii_hexdigit())
        || hash.len() != 64
        || !hash
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        || original.contains(['\\', ':'])
        || original != original.to_ascii_lowercase()
        || original.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return None;
    }
    let (stem, ext) = original.rsplit_once('.')?;
    let ext = match ext {
        "bik" => "mkv",
        "tga" => "tga",
        _ => return None,
    };
    Some(Entry {
        crc: u32::from_str_radix(crc, 16).ok()?,
        original,
        logical: format!("{stem}.{ext}"),
        object: format!("objects/{hash}.{ext}"),
    })
}
