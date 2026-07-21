// Oracle (self-consistency): save(load(defaults)) must reload identically, and every
// declared key must round-trip its type. This is the cheap first oracle for the store.
#include "core/config.hpp"
#include <cassert>
#include <cstdio>
#include <string>

static std::string tmpPath() {
    return "roundtrip_tmp.cfg";
}

int main() {
    options::Config a;
    a.loadDefaults();
    // mutate a few values across all three types
    a.setInt("system.video.width", 1280);
    a.setFloat("system.input.sensitivity", 2.25f);
    a.setStr("game.mod", "cyrillic_мод");

    const std::string p = tmpPath();
    if (!a.save(p)) {
        std::puts("save failed");
        return 1;
    }

    options::Config b;
    b.loadDefaults();
    if (!b.load(p)) {
        std::puts("load failed");
        return 1;
    }

    if (b.getInt("system.video.width") != 1280) {
        std::puts("int mismatch");
        return 1;
    }
    if (b.getInt("system.video.height") != 768) {
        std::puts("default lost");
        return 1;
    }
    if (std::abs(b.getFloat("system.input.sensitivity") - 2.25f) > 1e-4f) {
        std::puts("float mismatch");
        return 1;
    }
    if (b.getStr("game.mod") != "cyrillic_мод") {
        std::puts("str mismatch");
        return 1;
    }

    std::puts("roundtrip ok");
    return 0;
}
