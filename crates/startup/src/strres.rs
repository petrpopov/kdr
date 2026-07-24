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
pub fn decode_cp1251(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| CP1251[b as usize]).collect()
}

// 0x00..0x7F identity; 0x80..0xFF Windows-1251 → Unicode.
const CP1251: [char; 256] = build_cp1251();
const fn build_cp1251() -> [char; 256] {
    let mut t = ['\u{0}'; 256];
    let mut i = 0;
    while i < 128 {
        t[i] = i as u8 as char;
        i += 1;
    }
    // High range 0x80..=0xFF (Windows-1251).
    #[rustfmt::skip]
    let high: [char; 128] = [
        // 0x80
        '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
        '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}', '\u{040B}', '\u{040F}',
        // 0x90
        '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
        '\u{0098}', '\u{2122}', '\u{0459}', '\u{203A}', '\u{045A}', '\u{045C}', '\u{045B}', '\u{045F}',
        // 0xA0
        '\u{00A0}', '\u{040E}', '\u{045E}', '\u{0408}', '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}',
        '\u{0401}', '\u{00A9}', '\u{0404}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}',
        // 0xB0
        '\u{00B0}', '\u{00B1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
        '\u{0451}', '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
        // 0xC0  А..П
        '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
        '\u{0418}', '\u{0419}', '\u{041A}', '\u{041B}', '\u{041C}', '\u{041D}', '\u{041E}', '\u{041F}',
        // 0xD0  Р..Я
        '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
        '\u{0428}', '\u{0429}', '\u{042A}', '\u{042B}', '\u{042C}', '\u{042D}', '\u{042E}', '\u{042F}',
        // 0xE0  а..п
        '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
        '\u{0438}', '\u{0439}', '\u{043A}', '\u{043B}', '\u{043C}', '\u{043D}', '\u{043E}', '\u{043F}',
        // 0xF0  р..я
        '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
        '\u{0448}', '\u{0449}', '\u{044A}', '\u{044B}', '\u{044C}', '\u{044D}', '\u{044E}', '\u{044F}',
    ];
    let mut j = 0;
    while j < 128 {
        t[128 + j] = high[j];
        j += 1;
    }
    t
}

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
