#include "core/zipcrypto.hpp"
#include "core/crc32.hpp"

namespace mllfs {

// PKWARE key seeds (see APPNOTE.TXT, "Decryption").
ZipCrypto::ZipCrypto(const char* password)
    : k0_(0x12345678u), k1_(0x23456789u), k2_(0x34567890u) {
    for (const char* p = password; p && *p; ++p)
        updateKeys(static_cast<std::uint8_t>(*p));
}

void ZipCrypto::updateKeys(std::uint8_t plain) {
    k0_ = crc32Byte(k0_, plain);
    k1_ = (k1_ + (k0_ & 0xff)) & 0xffffffffu;
    k1_ = (k1_ * 134775813u + 1u) & 0xffffffffu;
    k2_ = crc32Byte(k2_, static_cast<std::uint8_t>((k1_ >> 24) & 0xff));
}

std::uint8_t ZipCrypto::decryptByte(std::uint8_t cipher) {
    std::uint16_t t = static_cast<std::uint16_t>((k2_ | 2) & 0xffffu);
    std::uint8_t ks = static_cast<std::uint8_t>((t * (t ^ 1u)) >> 8);
    std::uint8_t plain = static_cast<std::uint8_t>(cipher ^ ks);
    updateKeys(plain);
    return plain;
}

} // namespace mllfs
