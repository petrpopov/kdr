#pragma once
#include <cstddef>
#include <cstdint>

namespace mllfs {

// Traditional PKWARE ("ZipCrypto") stream cipher — the encryption used by the KDR
// .pak files (bit 0 of an entry's general-purpose flags). Three 32-bit keys are
// seeded from constants, mixed with the password, then advanced one step per
// decrypted plaintext byte. Reproduces ml_encrypted_zip's decrypt layer.
class ZipCrypto {
public:
    explicit ZipCrypto(const char* password);

    // Decrypt one ciphertext byte, returning the plaintext and advancing the keys.
    std::uint8_t decryptByte(std::uint8_t cipher);

private:
    void updateKeys(std::uint8_t plain);
    std::uint32_t k0_, k1_, k2_;
};

} // namespace mllfs
