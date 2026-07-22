#pragma once
#include "core/zip_archive.hpp"
#include <cstdint>
#include <map>
#include <optional>
#include <string>
#include <vector>

namespace mllfs {

// A mounted .pak — reimplements mll::fs::zip_sub_fs's read path (open, exists, size,
// read+decrypt+inflate). Entry names are matched exactly as stored in the archive.
class PakReader {
public:
    // Parse the central directory of an in-memory archive. Throws on a bad archive.
    PakReader(std::vector<std::uint8_t> image, std::string password);

    // Load a .pak from disk. Throws std::runtime_error if the file can't be read.
    static PakReader openFile(const std::string& path, const std::string& password);

    bool fileExists(const std::string& name) const;               // non-dir entry present?
    std::optional<std::uint32_t> fileSize(const std::string& name) const; // uncompressed size

    // Read one entry: decrypt (if encrypted) + inflate (if method 8) → plaintext bytes.
    // Throws std::runtime_error on: not found, wrong password (header check fails),
    // unknown method, inflate failure, or CRC-32 mismatch.
    std::vector<std::uint8_t> readFile(const std::string& name) const;

    const std::vector<ZipEntry>& entries() const { return entries_; }

private:
    const ZipEntry* find(const std::string& name) const;

    std::vector<std::uint8_t> image_;
    std::string password_;
    std::vector<ZipEntry> entries_;
    std::map<std::string, std::size_t> index_;   // stored name -> entries_ index
};

} // namespace mllfs
