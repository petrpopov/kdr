// Verifies options_core builds + links natively (macOS/Linux host compiler).
#include "core/config.hpp"
#include "core/mod_scan.hpp"
#include "core/video_modes.hpp"
#include <cstdio>

int main() {
    options::Config c;
    c.loadDefaults();
    std::printf("width=%d mod=%zu-entry api ok\n",
                c.getInt("system.video.width", -1),
                options::scanMods(".").size());
    return c.getInt("system.video.width", -1) == 1024 ? 0 : 1;
}
