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
