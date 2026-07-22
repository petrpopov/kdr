// Harness self-test (hermetic, always present): read the committed
// tests/data/enc_tiny.pak — a ZipCrypto archive (password "pw123") with a stored+
// encrypted entry (f.txt) and a deflated+encrypted entry (big.txt). Exercises the
// full read path (decrypt + inflate + CRC verify) with no external data.
// Labeled a self-test, NOT an oracle — the real oracle is data_unpacked_oracle_test.
#include "core/pak_reader.hpp"
#include <cstdio>
#include <string>

using mllfs::PakReader;

int main(int argc, char** argv) {
    if (argc < 2) { std::puts("usage: pak_read_selftest <enc_tiny.pak>"); return 2; }
    int fails = 0;
    auto check = [&](bool ok, const char* what) {
        if (!ok) { std::printf("FAIL: %s\n", what); ++fails; }
    };

    try {
        PakReader pak = PakReader::openFile(argv[1], "pw123");

        check(pak.fileExists("f.txt"), "f.txt exists");
        check(!pak.fileExists("nope.txt"), "nope.txt absent");
        check(pak.fileSize("f.txt").value_or(0) == 13, "f.txt size 13");

        auto f = pak.readFile("f.txt");
        check(std::string(f.begin(), f.end()) == "hello mll_fs\n", "f.txt content");

        std::string bigWant;
        for (int i = 0; i < 400; ++i) bigWant += "paradise cracked ";
        auto big = pak.readFile("big.txt");
        check(std::string(big.begin(), big.end()) == bigWant, "big.txt content (deflate+decrypt)");
    } catch (const std::exception& e) {
        std::printf("FAIL: unexpected exception: %s\n", e.what());
        ++fails;
    }

    // Wrong password must be rejected by the ZipCrypto header check.
    try {
        PakReader bad = PakReader::openFile(argv[1], "wrongpw");
        bad.readFile("f.txt");
        std::puts("FAIL: wrong password was accepted");
        ++fails;
    } catch (const std::exception&) {
        // expected
    }

    return fails == 0 ? 0 : 1;
}
