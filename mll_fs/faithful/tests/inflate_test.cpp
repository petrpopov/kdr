// Raw-DEFLATE roundtrip: `comp` is Python zlib's raw (wbits=-15) compression of
// ("The quick brown fox jumps over the lazy dog.\n" * 4) = 180 bytes. inflateRaw
// must recover it exactly.
#include "core/inflate.hpp"
#include <cstdint>
#include <cstdio>
#include <string>
#include <vector>

int main() {
    using namespace mllfs;
    std::string orig;
    for (int i = 0; i < 4; ++i) orig += "The quick brown fox jumps over the lazy dog.\n";

    const std::vector<std::uint8_t> comp = {
        0x0b, 0xc9, 0x48, 0x55, 0x28, 0x2c, 0xcd, 0x4c, 0xce, 0x56, 0x48, 0x2a, 0xca,
        0x2f, 0xcf, 0x53, 0x48, 0xcb, 0xaf, 0x50, 0xc8, 0x2a, 0xcd, 0x2d, 0x28, 0x56,
        0xc8, 0x2f, 0x4b, 0x2d, 0x52, 0x28, 0x01, 0x4a, 0xe7, 0x24, 0x56, 0x55, 0x2a,
        0xa4, 0xe4, 0xa7, 0xeb, 0x71, 0x85, 0x0c, 0x0e, 0xc5, 0x00};

    auto out = inflateRaw(comp.data(), comp.size(), orig.size());
    std::string got(out.begin(), out.end());
    if (got != orig) {
        std::printf("inflate mismatch: got %zu bytes, want %zu\n", got.size(), orig.size());
        return 1;
    }
    return 0;
}
