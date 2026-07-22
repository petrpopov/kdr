// Parse the central directory of tests/data/tiny.zip (path via argv[1]) and check the
// entry table: 3 entries (a stored dir + two deflated files), names/sizes/isDir.
#include "core/zip_archive.hpp"
#include <cstdio>
#include <fstream>
#include <string>
#include <vector>

static std::vector<std::uint8_t> slurp(const char* p) {
    std::ifstream f(p, std::ios::binary | std::ios::ate);
    std::streamoff n = f.tellg();
    std::vector<std::uint8_t> b(static_cast<std::size_t>(n < 0 ? 0 : n));
    f.seekg(0);
    if (!b.empty()) f.read(reinterpret_cast<char*>(b.data()), static_cast<std::streamsize>(b.size()));
    return b;
}

int main(int argc, char** argv) {
    if (argc < 2) { std::puts("usage: zip_archive_test <tiny.zip>"); return 2; }
    auto img = slurp(argv[1]);
    if (img.empty()) { std::printf("cannot read %s\n", argv[1]); return 2; }

    auto e = mllfs::parseCentralDirectory(img.data(), img.size());
    int fails = 0;
    auto check = [&](bool ok, const char* what) {
        if (!ok) { std::printf("FAIL: %s\n", what); ++fails; }
    };
    check(e.size() == 3, "3 entries");
    if (e.size() == 3) {
        check(e[0].name == "dir/" && e[0].isDir(), "dir/ is a directory");
        check(e[1].name == "dir/a.txt" && e[1].uncompSize == 5 && e[1].method == 8, "dir/a.txt 5B method8");
        check(e[2].name == "b.bin" && e[2].uncompSize == 30 && e[2].method == 8, "b.bin 30B method8");
    }
    return fails == 0 ? 0 : 1;
}
