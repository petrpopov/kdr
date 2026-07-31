//! locale/strres.txt loader: tab-separated `sysname<TAB>value<TAB>comment`, CP1251.
use crate::lsf::model::StrRef;
use std::collections::HashMap;

pub struct StrRes {
    map: HashMap<String, String>,
}
impl StrRes {
    /// Parse tab-separated content already decoded to UTF-8. Header row `sysname value comment` is skipped.
    pub fn parse(text: &str) -> Self {
        let mut map = HashMap::new();
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let mut it = line.split('\t');
            let (Some(k), Some(v)) = (it.next(), it.next()) else {
                continue;
            };
            if i == 0 && k == "sysname" {
                continue;
            }
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
        Self { map }
    }
    pub fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(|s| s.as_str())
    }
    pub fn resolve(&self, r: &StrRef) -> Option<&str> {
        self.get(&r.key)
    }
}

/// Decode CP1251 bytes to a String (Windows-1251 → UTF-8).
///
/// Every shipped text file is CP1251, so the table lives in `mll_core::text` where the level and
/// logic-table readers can share it; this re-export keeps the launcher's call sites unchanged.
pub use mll_core::text::decode_cp1251;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_tab_separated() {
        let s = StrRes::parse("sysname\tvalue\tcomment\napplication\tParadise Cracked Remaster\t\ncaption\tPCR Launcher\t");
        assert_eq!(s.get("application"), Some("Paradise Cracked Remaster"));
        assert_eq!(s.get("caption"), Some("PCR Launcher"));
    }
    #[test]
    fn cp1251_ascii_identity() {
        assert_eq!(decode_cp1251(b"abc"), "abc");
    }
    #[test]
    fn cp1251_cyrillic() {
        // 0xCF → 'П' (U+041F); 0xA8 → 'Ё'; 0xB8 → 'ё'; 0xE0 → 'а'.
        assert_eq!(decode_cp1251(&[0xCF]), "П");
        assert_eq!(decode_cp1251(&[0xA8]), "Ё");
        assert_eq!(decode_cp1251(&[0xB8]), "ё");
        assert_eq!(decode_cp1251(&[0xC0, 0xFF]), "Ая");
    }
}
