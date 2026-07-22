//! Raw DEFLATE decode (ZIP method 8, no zlib/gzip wrapper) via `miniz_oxide`. DEFLATE
//! decompression is deterministic, so the output is byte-identical to the original
//! engine's zlib inflate.
use miniz_oxide::inflate::decompress_to_vec;

/// Inflate a raw DEFLATE stream. `expected_out` is the entry's uncompressed size (used to
/// validate the result). Returns an error string on malformed input or a size mismatch.
pub fn inflate_raw(data: &[u8], expected_out: usize) -> Result<Vec<u8>, String> {
    if expected_out == 0 {
        return Ok(Vec::new());
    }
    let out = decompress_to_vec(data).map_err(|e| format!("inflate: {e:?}"))?;
    if out.len() != expected_out {
        return Err(format!(
            "inflate: size mismatch (got {}, want {expected_out})",
            out.len()
        ));
    }
    Ok(out)
}
