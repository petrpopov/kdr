// PRIMARY differential oracle (byte-exact ground truth). For every non-directory
// entry in a real .pak, our PakReader reads it and we byte-compare to the
// corresponding file under Data_unpacked/ (the pak's contents extracted verbatim).
//
// Env-gated so the suite stays green where the game isn't mounted:
//   KDR_PAK_DIR       dir holding Data/*.pak  (default: the T7 game dir)
//   KDR_UNPACKED_DIR  the byte-exact extracted tree
//   KDR_PAK_PASSWORD  the ZipCrypto password  (default: the known KDR pak password)
//
// Exit: 0 = all bytes matched, 1 = a mismatch/read error, 2 = paks unavailable (ctest
// treats 2 as "skipped" — never a false pass).
#include "core/pak_reader.hpp"
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

namespace fs = std::filesystem;

static std::string env(const char* k, const char* dflt) {
    const char* v = std::getenv(k);
    return v && *v ? std::string(v) : std::string(dflt);
}

static std::vector<std::uint8_t> slurp(const fs::path& p) {
    std::ifstream f(p, std::ios::binary | std::ios::ate);
    std::streamoff n = f.tellg();
    std::vector<std::uint8_t> b(static_cast<std::size_t>(n < 0 ? 0 : n));
    f.seekg(0);
    if (!b.empty()) f.read(reinterpret_cast<char*>(b.data()), static_cast<std::streamsize>(b.size()));
    return b;
}

int main() {
    const fs::path pakDir = env("KDR_PAK_DIR", "/Volumes/T7/Games/ParadiseCrackedRemaster/Data");
    const fs::path unpDir = env("KDR_UNPACKED_DIR", "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked");
    const std::string pw  = env("KDR_PAK_PASSWORD", "[removed]*******************");

    // kdr_scripts.pak is the smallest (1.2 MB, 216 entries) — fully verified here.
    const fs::path pak = pakDir / "kdr_scripts.pak";
    const fs::path root = unpDir / "kdr_scripts";
    if (!fs::exists(pak) || !fs::is_directory(root)) {
        std::printf("skipped: paks unavailable (%s / %s)\n", pak.c_str(), root.c_str());
        return 2;
    }

    mllfs::PakReader reader = mllfs::PakReader::openFile(pak.string(), pw);
    int checked = 0, fails = 0;
    for (const auto& e : reader.entries()) {
        if (e.isDir()) continue;
        std::vector<std::uint8_t> got;
        try {
            got = reader.readFile(e.name);
        } catch (const std::exception& ex) {
            std::printf("READ-FAIL %s: %s\n", e.name.c_str(), ex.what());
            ++checked; ++fails; continue;
        }
        ++checked;
        const fs::path wantPath = root / e.name;
        if (!fs::exists(wantPath)) {   // a missing extraction must fail, not silently
            std::printf("MISSING unpacked file: %s\n", e.name.c_str());
            ++fails; continue;         // (esp. for 0-byte entries, where empty==empty would falsely match)
        }
        std::vector<std::uint8_t> want = slurp(wantPath);
        if (got != want) {
            std::size_t off = 0;
            while (off < got.size() && off < want.size() && got[off] == want[off]) ++off;
            std::printf("MISMATCH %s: got %zu B, want %zu B, first diff @ %zu\n",
                        e.name.c_str(), got.size(), want.size(), off);
            ++fails;
        }
    }
    std::printf("data_unpacked oracle: verified %d/%d entries of kdr_scripts.pak, %d mismatches\n",
                checked - fails, checked, fails);
    // Any failure fails the oracle FIRST — a systematic read failure must never be
    // reported as "skipped". The skip code (2) is only for a genuinely empty archive.
    if (fails != 0) return 1;
    if (checked == 0) { std::puts("no entries checked"); return 2; }
    return 0;
}
