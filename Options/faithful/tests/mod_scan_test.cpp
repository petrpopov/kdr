// Oracle-style fixture test: scanning a known Mods\ tree with a CP1251 info.txt must
// yield the expected UTF-8 fields and the leading "no mod" entry.
#include "core/mod_scan.hpp"
#include <cstdio>

int main(int argc, char** argv) {
    if (argc < 2) {
        std::puts("usage: mod_scan_test <data_dir>");
        return 2;
    }
    auto mods = options::scanMods(argv[1]); // argv[1] contains a Mods/ subdir

    if (mods.empty() || !mods[0].dir.empty()) {
        std::puts("missing 'no mod' entry");
        return 1;
    }
    // [ДИЗ] the leading entry's label in the original is `<нет>` (string @0x40d758,
    // xref @0x408449 in sub_408380) — not "(без модификации)".
    if (mods[0].name != "<нет>") {
        std::printf("no-mod label=%s\n", mods[0].name.c_str());
        return 1;
    }
    bool found = false;
    for (const auto& m : mods) {
        if (m.dir == "DemoMod") {
            found = true;
            if (m.name != "Демо Мод") {
                std::printf("name=%s\n", m.name.c_str());
                return 1;
            }
            if (m.author != "Автор") {
                std::printf("author=%s\n", m.author.c_str());
                return 1;
            }
            if (m.desc != "Описание мода") {
                std::printf("desc=%s\n", m.desc.c_str());
                return 1;
            }
        }
    }
    if (!found) {
        std::puts("DemoMod not found");
        return 1;
    }
    std::puts("mod_scan ok");
    return 0;
}
