// Differential-oracle replay: for each golden case, run OUR Config and byte-compare its
// saved output to the captured expected.cfg. Golden dir passed as argv[1].
//   <root>/defaults/<case>/expected.cfg
//   <root>/set_save/<case>/{input.values, expected.cfg}
//   <root>/load_save/<case>/{input.cfg, expected.cfg}
//
// Exit codes: 0 = all cases matched, 1 = one or more mismatches / bad inputs,
//             2 = root exists but held zero cases (ctest maps this to "skipped"),
//             3 = usage error / root is not a directory (fails loudly, never skips).
#include "core/config.hpp"
#include <algorithm>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <unistd.h>

namespace fs = std::filesystem;

static std::string slurp(const fs::path& p) {
    std::ifstream f(p, std::ios::binary); std::ostringstream s; s << f.rdbuf(); return s.str();
}
// Strip CR so the original Windows binary's text-mode CRLF output compares equal to our
// POSIX LF output: the oracle verifies config SEMANTICS (keys/values/format/ordering),
// not line-ending bytes. No-op on the LF _selftest fixtures.
static void normalize(std::string& s) {
    s.erase(std::remove(s.begin(), s.end(), '\r'), s.end());
}
static std::string saveToString(const options::Config& c) {
    // Unique temp path per call: both ctest entries are the same binary with the same CWD,
    // so a fixed name would let parallel (ctest -j) runs clobber each other's temp file.
    static int counter = 0;
    const fs::path tmp = fs::temp_directory_path() /
        ("oracle_replay_" + std::to_string(::getpid()) + "_" + std::to_string(counter++) + ".cfg");
    c.save(tmp.string());
    std::string out = slurp(tmp);
    std::error_code ec; fs::remove(tmp, ec);
    return out;
}
// Returns false (and reports each offending line) when a value can't be parsed, so one
// machine-generated bad line marks the case failed instead of aborting the whole binary.
static bool applyValues(options::Config& c, const fs::path& valuesFile, const fs::path& dir) {
    std::ifstream f(valuesFile);
    std::string line;
    bool ok = true;
    while (std::getline(f, line)) {
        if (line.size() < 3) continue;
        char t = line[0];
        std::istringstream ss(line.substr(2));
        std::string key; ss >> key;
        std::string rest; std::getline(ss, rest);
        if (!rest.empty() && rest[0] == ' ') rest.erase(0, 1);
        try {
            if (t == 'i') c.setInt(key.c_str(), std::stoi(rest));
            else if (t == 'f') c.setFloat(key.c_str(), std::stof(rest));
            else if (t == 's') c.setStr(key.c_str(), rest);
        } catch (const std::exception&) {
            std::printf("BAD VALUE [%s] %s: %s\n", key.c_str(), dir.string().c_str(), line.c_str());
            ok = false;
        }
    }
    return ok;
}

int main(int argc, char** argv) {
    if (argc < 2) { std::puts("usage: oracle_replay_test <golden_root>"); return 3; }
    const fs::path root = argv[1];
    if (!fs::is_directory(root)) { std::printf("no golden dir: %s\n", argv[1]); return 3; }

    int cases = 0, fails = 0;
    // The frozen %f fixtures assume the C locale (the default); only a latent trap if some
    // TU ever calls setlocale to a comma-decimal locale.
    auto check = [&](const std::string& op, const fs::path& dir, std::string got,
                     std::string want) {
        ++cases;
        normalize(got); normalize(want);
        if (got != want) {
            ++fails;
            // Dump our actual output somewhere inspectable OUTSIDE the golden source tree
            // (so it isn't untracked noise) and print both paths for an immediate diff.
            const fs::path actual = fs::temp_directory_path() /
                ("oracle_actual_" + op + "_" + dir.filename().string() + ".cfg");
            { std::ofstream o(actual, std::ios::binary); o << got; }
            std::printf("MISMATCH [%s] %s\n  expected: %s\n  actual:   %s\n",
                        op.c_str(), dir.string().c_str(),
                        (dir / "expected.cfg").string().c_str(), actual.string().c_str());
        }
    };

    // defaults
    if (fs::is_directory(root / "defaults"))
    for (const auto& d : fs::directory_iterator(root / "defaults")) {
        if (!d.is_directory()) continue;
        options::Config c; c.loadDefaults();
        check("defaults", d.path(), saveToString(c), slurp(d.path() / "expected.cfg"));
    }
    // set_save
    if (fs::is_directory(root / "set_save"))
    for (const auto& d : fs::directory_iterator(root / "set_save")) {
        if (!d.is_directory()) continue;
        options::Config c; c.loadDefaults();
        if (!applyValues(c, d.path() / "input.values", d.path())) { ++cases; ++fails; continue; }
        check("set_save", d.path(), saveToString(c), slurp(d.path() / "expected.cfg"));
    }
    // load_save
    if (fs::is_directory(root / "load_save"))
    for (const auto& d : fs::directory_iterator(root / "load_save")) {
        if (!d.is_directory()) continue;
        options::Config c; c.loadDefaults();
        c.load((d.path() / "input.cfg").string());
        check("load_save", d.path(), saveToString(c), slurp(d.path() / "expected.cfg"));
    }

    std::printf("oracle replay: %d cases, %d mismatches\n", cases, fails);
    if (cases == 0) { std::puts("no cases found"); return 2; }
    return fails == 0 ? 0 : 1;
}
