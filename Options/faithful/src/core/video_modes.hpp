// core/video_modes.hpp — platform-free video-mode value type + dedupe/sort.
#pragma once

#include <vector>

namespace options {

/// @brief A display mode enumerated from the OS. Plain data, no platform types.
struct VideoMode {
    int w;    ///< pixel width
    int h;    ///< pixel height
    int bpp;  ///< bit depth
    int freq; ///< refresh rate, Hz
};

/// @brief Sort by (w,h,bpp,freq) ascending and remove exact duplicates, in place.
void dedupeSortModes(std::vector<VideoMode>& modes);

} // namespace options
