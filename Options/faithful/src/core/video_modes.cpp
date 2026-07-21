// core/video_modes.cpp
#include "core/video_modes.hpp"

#include <algorithm>

namespace options {

void dedupeSortModes(std::vector<VideoMode>& m) {
    std::sort(m.begin(), m.end(), [](const VideoMode& a, const VideoMode& b) {
        if (a.w != b.w)
            return a.w < b.w;
        if (a.h != b.h)
            return a.h < b.h;
        if (a.bpp != b.bpp)
            return a.bpp < b.bpp;
        return a.freq < b.freq;
    });
    m.erase(std::unique(m.begin(), m.end(),
                        [](const VideoMode& a, const VideoMode& b) {
                            return a.w == b.w && a.h == b.h && a.bpp == b.bpp && a.freq == b.freq;
                        }),
            m.end());
}

} // namespace options
