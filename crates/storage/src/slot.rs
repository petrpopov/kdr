use mll_core::io::{IbinStream, ObinStream};

/// A serialized reference to another persistent object — a `Storage::PtrJunction` id. On the wire
/// it is a single little-endian `u32`; the null reference (`WriteSlot::writeNull`) is `0xFFFF_FFFF`.
/// Width + null sentinel were established by solving the ref width from 3098 real `[Vis.*]` object
/// bodies across all 32 `.mllev` maps (and corroborated by decompiling Storage's slot). We preserve
/// the raw id verbatim; resolving it to an object pointer is not needed for a byte-exact round-trip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ref(pub u32);

impl Ref {
    /// The null reference.
    pub const NULL: Ref = Ref(0xFFFF_FFFF);
    pub fn is_null(&self) -> bool {
        self.0 == Self::NULL.0
    }
}

/// The write-side field visitor (`Storage::WriteSlot`). An object's `store` writes its fields
/// here; the `Repository` frames the result as `[u32 len][bytes]`.
#[derive(Default)]
pub struct WriteSlot {
    out: ObinStream,
}

impl WriteSlot {
    pub fn new() -> Self {
        Self {
            out: ObinStream::new(),
        }
    }
    /// Raw field bytes (used by `RawPersistent`; typed objects will get typed helpers later).
    pub fn write_bytes(&mut self, b: &[u8]) {
        self.out.write_bytes(b);
    }
    pub fn write_u32(&mut self, v: u32) {
        self.out.write_u32(v);
    }
    /// Write a NUL-terminated string field (`ostream.write(c_str, size()+1)`).
    pub fn write_string(&mut self, s: &str) {
        self.out.write_cstr(s);
    }
    /// Write an object reference (junction id) as a little-endian u32.
    pub fn write_ref(&mut self, r: Ref) {
        self.out.write_u32(r.0);
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.out.into_bytes()
    }
}

/// The read-side field visitor (`Storage::ReadSlot`) — reads over one object's blob bytes.
pub struct ReadSlot<'a> {
    inp: IbinStream<'a>,
}

impl<'a> ReadSlot<'a> {
    pub fn new(blob: &'a [u8]) -> Self {
        Self {
            inp: IbinStream::new(blob),
        }
    }
    pub fn read_u32(&mut self) -> Result<u32, mll_core::io::StreamError> {
        self.inp.read_u32()
    }
    /// Read `n` raw bytes (a POD field's little-endian image).
    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], mll_core::io::StreamError> {
        self.inp.read_bytes(n)
    }
    /// Read a NUL-terminated string field.
    pub fn read_string(&mut self) -> Result<String, mll_core::io::StreamError> {
        self.inp.read_cstr()
    }
    /// Read an object reference (junction id) — a little-endian u32.
    pub fn read_ref(&mut self) -> Result<Ref, mll_core::io::StreamError> {
        Ok(Ref(self.inp.read_u32()?))
    }
    /// Number of unread bytes in this object's blob.
    pub fn remaining(&self) -> usize {
        self.inp.remaining()
    }
    /// The remaining unread bytes of this object's blob.
    pub fn rest(&mut self) -> &'a [u8] {
        let n = self.inp.remaining();
        self.inp.read_bytes(n).unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ref_is_a_le_u32_null_is_ffffffff() {
        assert_eq!(Ref::NULL.0, 0xFFFF_FFFF);
        assert!(Ref::NULL.is_null());
        assert!(!Ref(0).is_null());

        let mut w = WriteSlot::new();
        w.write_ref(Ref(0x0102_0304));
        w.write_ref(Ref::NULL);
        let body = w.into_bytes();
        assert_eq!(body, vec![0x04, 0x03, 0x02, 0x01, 0xFF, 0xFF, 0xFF, 0xFF]);

        let mut r = ReadSlot::new(&body);
        assert_eq!(r.read_ref().unwrap(), Ref(0x0102_0304));
        assert_eq!(r.read_ref().unwrap(), Ref::NULL);
    }

    #[test]
    fn string_and_bytes_helpers_roundtrip() {
        let mut w = WriteSlot::new();
        w.write_string("[Vis.Node]");
        w.write_bytes(&[1, 2, 3, 4]);
        let body = w.into_bytes();
        assert_eq!(&body[..11], b"[Vis.Node]\0"); // NUL-terminated, no length prefix

        let mut r = ReadSlot::new(&body);
        assert_eq!(r.read_string().unwrap(), "[Vis.Node]");
        assert_eq!(r.read_bytes(4).unwrap(), &[1, 2, 3, 4]);
    }
}
