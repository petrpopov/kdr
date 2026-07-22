// fs_path normalization cases, per recon/RECON.md (fs_path::analyzeRawData):
// lowercase, backslash->slash, strip one leading + one trailing slash, split on '/'.
#include "core/fs_path.hpp"
#include <cstdio>
#include <string>
#include <vector>

using mllfs::FsPath;

static int fails = 0;
static void expect(const std::string& raw, const std::vector<std::string>& want,
                   const std::string& wantStr) {
    FsPath p(raw);
    bool ok = p.components() == want && p.toStr() == wantStr;
    if (!ok) {
        std::printf("FAIL [%s]: got {", raw.c_str());
        for (auto& c : p.components()) std::printf("%s|", c.c_str());
        std::printf("} toStr='%s'\n", p.toStr().c_str());
        ++fails;
    }
}

int main() {
    expect("Scripts\\Acts\\ann.act", {"scripts", "acts", "ann.act"}, "scripts/acts/ann.act");
    expect("/Pictures/Interface/", {"pictures", "interface"}, "pictures/interface");
    expect("a/b/c", {"a", "b", "c"}, "a/b/c");
    expect("SINGLE", {"single"}, "single");
    expect("", {}, "");
    expect("/", {}, "");
    expect("MixEd\\Slash/Style", {"mixed", "slash", "style"}, "mixed/slash/style");
    return fails == 0 ? 0 : 1;
}
