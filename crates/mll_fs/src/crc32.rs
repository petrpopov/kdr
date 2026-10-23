//! Standard CRC-32 (IEEE 802.3, poly 0xEDB88320) shared by ZIP entry checksums and
//! the ZipCrypto key schedule.

const TABLE: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut n = 0usize;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        t[n] = c;
        n += 1;
    }
    t
};

/// Fold one byte into a running CRC the exact way PKWARE's cipher does:
/// `TABLE[(crc ^ b) & 0xff] ^ (crc >> 8)`.
#[inline]
pub fn crc32_byte(crc: u32, b: u8) -> u32 {
    TABLE[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8)
}

/// CRC-32 of a buffer (pre/post-conditioned with 0xFFFFFFFF, as ZIP stores it).
pub fn crc32(data: &[u8]) -> u32 {
    // Табличный/SIMD-расчёт крейта: на килобайтах в десятки раз быстрее побайтного.
    crc32fast::hash(data)
}

#[cfg(test)]
mod tests {
    use super::crc32;
    #[test]
    fn known_vector() {
        // CRC-32 of "123456789" is the canonical 0xCBF43926.
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        // Побайтный расчёт шифра даёт то же значение, что и быстрый.
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 31 + 7) as u8).collect();
        let slow = data
            .iter()
            .fold(0xFFFF_FFFFu32, |c, &b| super::crc32_byte(c, b))
            ^ 0xFFFF_FFFF;
        assert_eq!(crc32(&data), slow);
    }
}
