use mll_core::io::{IbinStream, ObinStream};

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
    /// The remaining unread bytes of this object's blob.
    pub fn rest(&mut self) -> &'a [u8] {
        let n = self.inp.remaining();
        self.inp.read_bytes(n).unwrap_or(&[])
    }
}
