// mask_regex behavior, per recon/RECON.md: '*'/'?' expand to a restricted char class
// (which excludes '/'), regex metachars are escaped, matching is on lowercased names.
#include "core/mask.hpp"
#include <cstdio>
#include <string>

static int fails = 0;
static void expect(const std::string& mask, const std::string& name, bool want) {
    bool got = mllfs::Mask(mask).matches(name);
    if (got != want) {
        std::printf("FAIL mask '%s' vs '%s': got %d want %d\n",
                    mask.c_str(), name.c_str(), got, want);
        ++fails;
    }
}

int main() {
    expect("*.act", "ann.act", true);
    expect("*.act", "ann.seng", false);
    expect("*.act", "act", false);            // '*' is one-or-more of the class
    expect("?.act", "a.act", true);
    expect("?.act", "ab.act", false);
    expect("weapon_*.txt", "weapon_ak47.txt", true);
    expect("*.txt", "dir/a.txt", false);      // '*' class excludes '/', so no crossing
    expect("ann.act", "ann.act", true);       // literal, '.' escaped
    expect("ann.act", "annxact", false);      // '.' must be a literal dot
    if (!mllfs::Mask("*.act").isValid()) { std::puts("FAIL: '*.act' should be valid"); ++fails; }
    return fails == 0 ? 0 : 1;
}
