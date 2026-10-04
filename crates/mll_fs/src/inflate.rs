//! Raw DEFLATE decode (ZIP method 8, no zlib/gzip wrapper) via `miniz_oxide`. DEFLATE
//! decompression is deterministic, so the output is byte-identical to the original
//! engine's zlib inflate.
use crate::error::{FsError, FsResult};
use miniz_oxide::inflate::decompress_to_vec;

/// Inflate a raw DEFLATE stream. `expected_out` is the entry's uncompressed size (used to
/// validate the result). Returns an error string on malformed input or a size mismatch.
pub fn inflate_raw(data: &[u8], expected_out: usize) -> FsResult<Vec<u8>> {
    if expected_out == 0 {
        return Ok(Vec::new());
    }
    let out = decompress_to_vec(data).map_err(|e| FsError::Inflate(format!("{e:?}")))?;
    if out.len() != expected_out {
        return Err(FsError::InflateSize {
            got: out.len(),
            want: expected_out,
        });
    }
    Ok(out)
}
