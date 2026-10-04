// crates/mll_core/src/named_vars.rs
//! `mll::utils::named_vars` — an insertion-ordered string→string variable map with the engine's
//! text and binary serialization formats. See `recon/RECON.md` for the pinned wire formats.
use crate::text::{read_quoted, write_quoted, Reader, TextError};

/// Ошибка разбора `NamedVars` (текстовый или двоичный вид).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NamedVarsError {
    #[error(transparent)]
    Text(#[from] TextError),
    #[error("Ошибка при чтении: expected quoted name")]
    ExpectedQuotedName,
    #[error("truncated: no count")]
    TruncatedNoCount,
    #[error("truncated: unterminated string")]
    TruncatedString,
}

/// Insertion-ordered `(name, value)` string pairs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedVars {
    entries: Vec<(String, String)>,
}

impl NamedVars {
    pub fn new() -> Self {
        NamedVars::default()
    }
    /// Get a value by name (exact match).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
    /// Set (insert or overwrite in place, preserving position).
    pub fn set(&mut self, name: &str, value: &str) {
        if let Some(e) = self.entries.iter_mut().find(|(k, _)| k == name) {
            e.1 = value.to_string();
        } else {
            self.entries.push((name.to_string(), value.to_string()));
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = &(String, String)> {
        self.entries.iter()
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Text serialize: `"{\n"` + per entry `"<name>" "<value>"\n` + `"}"`.
    pub fn to_text(&self) -> String {
        let mut out = String::from("{\n");
        for (k, v) in &self.entries {
            write_quoted(&mut out, k);
            out.push(' ');
            write_quoted(&mut out, v);
            out.push('\n');
        }
        out.push('}');
        out
    }

    /// Text parse: verify `{`, read `"name" "value"` pairs until `}`.
    pub fn from_text(s: &str) -> Result<Self, NamedVarsError> {
        let mut r = Reader::new(s);
        r.expect_literal("{")?;
        let mut nv = NamedVars::new();
        loop {
            r.skip_ws();
            match r.peek() {
                Some(b'}') => break,
                Some(b'"') => {}
                _ => return Err(NamedVarsError::ExpectedQuotedName),
            }
            let name = read_quoted(&mut r)?;
            let value = read_quoted(&mut r)?;
            nv.set(&name, &value);
        }
        Ok(nv)
    }

    /// Binary serialize: `u32` count (LE) + per entry NUL-terminated name, NUL-terminated value.
    pub fn to_binary(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for (k, v) in &self.entries {
            out.extend_from_slice(k.as_bytes());
            out.push(0);
            out.extend_from_slice(v.as_bytes());
            out.push(0);
        }
        out
    }

    /// Binary parse (inverse of `to_binary`).
    pub fn from_binary(bytes: &[u8]) -> Result<Self, NamedVarsError> {
        if bytes.len() < 4 {
            return Err(NamedVarsError::TruncatedNoCount);
        }
        let count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let mut pos = 4;
        let read_cstr = |pos: &mut usize| -> Result<String, NamedVarsError> {
            let start = *pos;
            while *pos < bytes.len() && bytes[*pos] != 0 {
                *pos += 1;
            }
            if *pos >= bytes.len() {
                return Err(NamedVarsError::TruncatedString);
            }
            let s = String::from_utf8_lossy(&bytes[start..*pos]).into_owned();
            *pos += 1; // skip NUL
            Ok(s)
        };
        let mut nv = NamedVars::new();
        for _ in 0..count {
            let name = read_cstr(&mut pos)?;
            let value = read_cstr(&mut pos)?;
            nv.set(&name, &value);
        }
        Ok(nv)
    }
}
