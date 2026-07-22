#include "core/zip_archive.hpp"
#include <cstring>
#include <stdexcept>

namespace mllfs {
namespace {

std::uint16_t rd16(const std::uint8_t* p) {
    return static_cast<std::uint16_t>(p[0] | (p[1] << 8));
}
std::uint32_t rd32(const std::uint8_t* p) {
    return static_cast<std::uint32_t>(p[0]) | (static_cast<std::uint32_t>(p[1]) << 8) |
           (static_cast<std::uint32_t>(p[2]) << 16) | (static_cast<std::uint32_t>(p[3]) << 24);
}

constexpr std::uint32_t kEocdSig    = 0x06054b50; // End Of Central Directory
constexpr std::uint32_t kCenSig     = 0x02014b50; // Central directory file header

} // namespace

std::vector<ZipEntry> parseCentralDirectory(const std::uint8_t* zip, std::size_t size) {
    if (size < 22) throw std::runtime_error("zip: too small for EOCD");

    // The EOCD is at the end, before an up-to-64KB comment. Scan backwards for its
    // signature (the comment could in theory contain the signature bytes, so also
    // require the recorded comment length to reach exactly the end of the buffer).
    std::size_t eocd = 0;
    bool found = false;
    const std::size_t maxBack = size < (22 + 0xFFFF) ? size : (22 + 0xFFFF);
    for (std::size_t back = 22; back <= maxBack; ++back) {
        std::size_t pos = size - back;
        if (rd32(zip + pos) == kEocdSig) {
            std::uint16_t commentLen = rd16(zip + pos + 20);
            if (pos + 22 + commentLen == size) { eocd = pos; found = true; break; }
        }
    }
    if (!found) throw std::runtime_error("zip: End-Of-Central-Directory not found");

    const std::uint16_t total   = rd16(zip + eocd + 10); // entries in this disk
    const std::uint32_t cdSize  = rd32(zip + eocd + 12);
    const std::uint32_t cdStart = rd32(zip + eocd + 16);
    if (static_cast<std::size_t>(cdStart) + cdSize > size)
        throw std::runtime_error("zip: central directory out of bounds");

    std::vector<ZipEntry> entries;
    entries.reserve(total);
    std::size_t p = cdStart;
    const std::size_t cdEnd = static_cast<std::size_t>(cdStart) + cdSize;
    for (std::uint16_t i = 0; i < total; ++i) {
        if (p + 46 > cdEnd) throw std::runtime_error("zip: truncated central header");
        if (rd32(zip + p) != kCenSig) throw std::runtime_error("zip: bad central signature");

        ZipEntry e;
        e.flags             = rd16(zip + p + 8);
        e.method            = rd16(zip + p + 10);
        e.dosTime           = rd16(zip + p + 12);
        e.dosDate           = rd16(zip + p + 14);
        e.crc32             = rd32(zip + p + 16);
        e.compSize          = rd32(zip + p + 20);
        e.uncompSize        = rd32(zip + p + 24);
        const std::uint16_t nameLen  = rd16(zip + p + 28);
        const std::uint16_t extraLen = rd16(zip + p + 30);
        const std::uint16_t cmtLen   = rd16(zip + p + 32);
        e.localHeaderOffset = rd32(zip + p + 42);

        const std::size_t nameOff = p + 46;
        if (nameOff + nameLen > cdEnd) throw std::runtime_error("zip: name out of bounds");
        e.name.assign(reinterpret_cast<const char*>(zip + nameOff), nameLen);

        entries.push_back(std::move(e));
        p = nameOff + nameLen + extraLen + cmtLen;
    }
    return entries;
}

} // namespace mllfs
