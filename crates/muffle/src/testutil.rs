//! Test-only helpers (public so integration tests can use them).
#![doc(hidden)]

/// Build a minimal PCM16 RIFF/WAVE file in memory.
pub fn wav_i16(rate: u32, channels: u16, data: &[i16]) -> Vec<u8> {
    let byte_rate = rate * channels as u32 * 2;
    let block_align = channels * 2;
    let data_len = (data.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data.len() * 2);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&byte_rate.to_le_bytes());
    v.extend_from_slice(&block_align.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in data {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}
