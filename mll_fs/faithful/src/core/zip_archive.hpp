#pragma once
#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

namespace mllfs {

// One entry from a ZIP central directory.
struct ZipEntry {
    std::string   name;                // as stored (forward slashes; dirs end with '/')
    std::uint16_t method = 0;          // 0 = stored, 8 = deflate (only these two occur)
    std::uint16_t flags = 0;           // bit 0 => ZipCrypto-encrypted
    std::uint32_t crc32 = 0;
    std::uint32_t compSize = 0;
    std::uint32_t uncompSize = 0;
    std::uint16_t dosTime = 0;         // for the ZipCrypto header check when bit 3 is set
    std::uint16_t dosDate = 0;
    std::uint32_t localHeaderOffset = 0;

    bool isDir() const { return !name.empty() && name.back() == '/'; }
    bool encrypted() const { return (flags & 0x1) != 0; }
    bool hasDataDescriptor() const { return (flags & 0x8) != 0; }
};

// Parse the central directory of an in-memory ZIP image into an entry table.
// Throws std::runtime_error if the End-Of-Central-Directory record is missing or a
// central-directory record is malformed / out of bounds.
std::vector<ZipEntry> parseCentralDirectory(const std::uint8_t* zip, std::size_t size);

} // namespace mllfs
