#pragma once
#include <cstddef>
#include <cstdint>
#include <vector>

namespace mllfs {

// Decompress a raw DEFLATE stream (no zlib/gzip wrapper) — the format ZIP stores for
// method 8 (Defl:N). `expectedOut` is the entry's uncompressed size. Throws
// std::runtime_error on malformed input or an output-size mismatch.
std::vector<std::uint8_t> inflateRaw(const std::uint8_t* data, std::size_t size,
                                     std::size_t expectedOut);

} // namespace mllfs
