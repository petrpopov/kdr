#pragma once
#include <cstddef>
#include <cstdint>

namespace mllfs {

// The standard CRC-32 (IEEE 802.3, polynomial 0xEDB88320) used by both ZIP entry
// checksums and the ZipCrypto key schedule. Header-only so zipcrypto and pak_reader
// share one implementation (DRY). `crc32Byte` folds a single byte the exact way
// PKWARE's cipher does: TAB[(crc ^ b) & 0xff] ^ (crc >> 8).
namespace detail {
inline const std::uint32_t* crc32Table() {
    static std::uint32_t tab[256];
    static bool init = false;
    if (!init) {
        for (std::uint32_t n = 0; n < 256; ++n) {
            std::uint32_t c = n;
            for (int k = 0; k < 8; ++k)
                c = (c & 1) ? (0xEDB88320u ^ (c >> 1)) : (c >> 1);
            tab[n] = c;
        }
        init = true;
    }
    return tab;
}
} // namespace detail

inline std::uint32_t crc32Byte(std::uint32_t crc, std::uint8_t b) {
    return detail::crc32Table()[(crc ^ b) & 0xff] ^ (crc >> 8);
}

// CRC-32 of a buffer (pre/post-conditioned with 0xFFFFFFFF, as ZIP stores it).
inline std::uint32_t crc32(const std::uint8_t* data, std::size_t size) {
    std::uint32_t c = 0xFFFFFFFFu;
    for (std::size_t i = 0; i < size; ++i) c = crc32Byte(c, data[i]);
    return c ^ 0xFFFFFFFFu;
}

} // namespace mllfs
