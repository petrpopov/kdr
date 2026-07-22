#include "core/inflate.hpp"
#include "miniz.h"
#include <stdexcept>

namespace mllfs {

std::vector<std::uint8_t> inflateRaw(const std::uint8_t* data, std::size_t size,
                                     std::size_t expectedOut) {
    if (expectedOut == 0) return {};   // empty entry: no output buffer to hand to tinfl
    std::vector<std::uint8_t> out(expectedOut);
    // flags = 0  => raw DEFLATE (no zlib header, no adler32). Matches ZIP method 8.
    std::size_t n = tinfl_decompress_mem_to_mem(
        out.empty() ? nullptr : out.data(), out.size(), data, size, 0);
    if (n == TINFL_DECOMPRESS_MEM_TO_MEM_FAILED)
        throw std::runtime_error("inflateRaw: DEFLATE decode failed");
    if (n != expectedOut)
        throw std::runtime_error("inflateRaw: output size mismatch");
    return out;
}

} // namespace mllfs
