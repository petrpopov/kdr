use mll_core::io::{IbinStream, ObinStream};

/// A `{major, minor}` version, written/read as two consecutive LE u32.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

impl Version {
    pub fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }
    pub fn store(&self, w: &mut ObinStream) {
        w.write_u32(self.major);
        w.write_u32(self.minor);
    }
    pub fn restore(r: &mut IbinStream) -> Result<Self, mll_core::io::StreamError> {
        let major = r.read_u32()?;
        let minor = r.read_u32()?;
        Ok(Self { major, minor })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_roundtrips_as_two_u32() {
        let mut w = ObinStream::new();
        Version::new(1, 0).store(&mut w);
        assert_eq!(w.as_bytes(), &[1, 0, 0, 0, 0, 0, 0, 0]);
        let mut r = IbinStream::new(w.as_bytes());
        assert_eq!(Version::restore(&mut r).unwrap(), Version::new(1, 0));
    }
}
