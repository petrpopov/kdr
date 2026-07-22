#include "core/pak_reader.hpp"
#include "core/crc32.hpp"
#include "core/inflate.hpp"
#include "core/zipcrypto.hpp"
#include <cstring>
#include <fstream>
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
constexpr std::uint32_t kLocalSig = 0x04034b50; // Local file header
constexpr std::size_t   kEncHeader = 12;        // ZipCrypto encryption header size

} // namespace

PakReader::PakReader(std::vector<std::uint8_t> image, std::string password)
    : image_(std::move(image)), password_(std::move(password)) {
    entries_ = parseCentralDirectory(image_.data(), image_.size());
    for (std::size_t i = 0; i < entries_.size(); ++i) index_[entries_[i].name] = i;
}

PakReader PakReader::openFile(const std::string& path, const std::string& password) {
    std::ifstream f(path, std::ios::binary | std::ios::ate);
    if (!f) throw std::runtime_error("pak: cannot open " + path);
    const std::streamoff n = f.tellg();
    if (n < 0) throw std::runtime_error("pak: cannot size " + path);
    std::vector<std::uint8_t> buf(static_cast<std::size_t>(n));
    f.seekg(0);
    if (n > 0 && !f.read(reinterpret_cast<char*>(buf.data()), n))
        throw std::runtime_error("pak: cannot read " + path);
    return PakReader(std::move(buf), password);
}

const ZipEntry* PakReader::find(const std::string& name) const {
    auto it = index_.find(name);
    return it == index_.end() ? nullptr : &entries_[it->second];
}

bool PakReader::fileExists(const std::string& name) const {
    const ZipEntry* e = find(name);
    return e && !e->isDir();
}

std::optional<std::uint32_t> PakReader::fileSize(const std::string& name) const {
    const ZipEntry* e = find(name);
    if (!e || e->isDir()) return std::nullopt;
    return e->uncompSize;
}

std::vector<std::uint8_t> PakReader::readFile(const std::string& name) const {
    const ZipEntry* e = find(name);
    if (!e) throw std::runtime_error("pak: entry not found: " + name);
    if (e->isDir()) throw std::runtime_error("pak: is a directory: " + name);

    // Locate the file data via the LOCAL header (its name/extra lengths may differ
    // from the central directory's, so we must re-read them here).
    const std::size_t lh = e->localHeaderOffset;
    if (lh + 30 > image_.size()) throw std::runtime_error("pak: local header out of bounds");
    if (rd32(image_.data() + lh) != kLocalSig)
        throw std::runtime_error("pak: bad local header signature: " + name);
    const std::uint16_t lNameLen  = rd16(image_.data() + lh + 26);
    const std::uint16_t lExtraLen = rd16(image_.data() + lh + 28);
    std::size_t dataOff = lh + 30 + lNameLen + lExtraLen;
    std::size_t dataLen = e->compSize;
    if (dataOff + dataLen > image_.size())
        throw std::runtime_error("pak: file data out of bounds: " + name);

    const std::uint8_t* src = image_.data() + dataOff;

    // Decrypt (ZipCrypto) if needed: the first 12 bytes are the encryption header;
    // its last byte must match the password-check byte.
    std::vector<std::uint8_t> plain;    // decrypted compressed (or stored) bytes
    const std::uint8_t* comp = src;
    std::size_t compLen = dataLen;
    if (e->encrypted()) {
        if (dataLen < kEncHeader) throw std::runtime_error("pak: encrypted data too short: " + name);
        ZipCrypto zc(password_.c_str());
        std::uint8_t hdr[kEncHeader];
        for (std::size_t i = 0; i < kEncHeader; ++i) hdr[i] = zc.decryptByte(src[i]);
        const std::uint8_t check = e->hasDataDescriptor()
            ? static_cast<std::uint8_t>((e->dosTime >> 8) & 0xff)
            : static_cast<std::uint8_t>((e->crc32 >> 24) & 0xff);
        if (hdr[kEncHeader - 1] != check)
            throw std::runtime_error("pak: wrong password / bad header for: " + name);
        plain.resize(dataLen - kEncHeader);
        for (std::size_t i = 0; i < plain.size(); ++i) plain[i] = zc.decryptByte(src[kEncHeader + i]);
        comp = plain.data();
        compLen = plain.size();
    }

    std::vector<std::uint8_t> out;
    if (e->method == 0) {                     // stored
        out.assign(comp, comp + compLen);
    } else if (e->method == 8) {              // deflate
        out = inflateRaw(comp, compLen, e->uncompSize);
    } else {
        throw std::runtime_error("pak: unknown compression method for: " + name);
    }

    if (out.size() != e->uncompSize)
        throw std::runtime_error("pak: size mismatch for: " + name);
    if (crc32(out.data(), out.size()) != e->crc32)
        throw std::runtime_error("pak: CRC-32 mismatch for: " + name);
    return out;
}

} // namespace mllfs
