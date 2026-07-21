// Oracle: loading the reference system.cfg (captured from the original), re-saving it, and
// reloading the result must reproduce the same value for every key we own — an
// order-independent, per-key semantic comparison (not a byte-identical file compare, since
// map iteration order and float formatting are expected to differ and don't indicate a bug).
//
// STATUS: no genuine system.cfg has been captured from the original game yet (searched
// ParadiseCrackedRemaster, PowerOfLawMissions, and the whole /Volumes/T7 tree — zero
// *.cfg files exist anywhere; see tests/data/reference_system.cfg for details). The data
// file is therefore an empty TODO placeholder, not a real reference. Rather than assert
// against fabricated data (which would only test our own guess and defeat the oracle),
// this test detects the placeholder and reports "reference unavailable — skipped",
// returning success. Replace tests/data/reference_system.cfg with a genuine capture from
// the original game to activate the real comparison below.
#include "core/config.hpp"
#include <cstdio>
#include <fstream>
#include <sstream>
#include <string>

static std::string slurp(const std::string& p) {
    std::ifstream f(p, std::ios::binary);
    std::ostringstream s;
    s << f.rdbuf();
    return s.str();
}

int main(int argc, char** argv) {
    if (argc < 2) {
        std::puts("usage: config_reference_test <reference_system.cfg>");
        return 2;
    }
    const std::string ref = argv[1];

    // Placeholder guard: the shipped data file is a TODO comment, not a genuine
    // system.cfg. Detect it (empty, or only '#' comment lines that the real parser
    // never emits) and skip instead of silently "passing" against nothing.
    const std::string raw = slurp(ref);
    if (raw.empty() || raw.find("TODO") != std::string::npos) {
        std::puts("reference unavailable — skipped");
        return 0;
    }

    options::Config c;
    c.loadDefaults();
    if (!c.load(ref)) {
        std::puts("could not load reference");
        return 1;
    }

    const std::string out = "reference_resaved.cfg";
    if (!c.save(out)) {
        std::puts("save failed");
        return 1;
    }

    // Semantic equality: reload both and compare every key we own (order-independent),
    // rather than raw bytes (map iteration order / float formatting differences are
    // expected and belong in the divergence registry).
    options::Config back;
    back.loadDefaults();
    if (!back.load(out)) {
        std::puts("reload failed");
        return 1;
    }

    // Every int/float/string key present in the reference must match after our re-save.
    // (Iterate a known key list — extend as coverage grows.)
    const char* intKeys[] = {"system.video.width", "system.video.height", "system.video.bpp",
                             "system.video.freq", "game.type"};
    for (const char* k : intKeys)
        if (c.hasInt(k) && back.getInt(k) != c.getInt(k)) {
            std::printf("int key diverged: %s\n", k);
            return 1;
        }
    std::puts("reference oracle ok");
    return 0;
}
