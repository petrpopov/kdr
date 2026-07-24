//! Binary byte streams — the faithful `mll::io::obinstream` / `mll::io::ibinstream`.
//! Encoding: u32 = 4 bytes LE; string = raw bytes + trailing NUL (no length prefix).

/// Error from reading a truncated / malformed binary stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamError {
    /// Wanted `need` more bytes at `pos`, only `have` remained.
    UnexpectedEof {
        pos: usize,
        need: usize,
        have: usize,
    },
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
