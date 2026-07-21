// win32/video_enum.hpp — real DirectDraw-free display enumeration (EnumDisplay*).
#pragma once

#include <string>
#include <vector>

#include "core/video_modes.hpp"

namespace options::win32 {

/// @brief A Direct3D device choice shown in the UI.
struct VideoDevice {
    std::wstring name;   ///< "Direct3D HAL", "RGB Emulation"
    bool isHardware;     ///< HAL/T&L = true, RGB Emulation = false
};

/// @brief One display adapter with its devices and (deduped/sorted) modes.
struct VideoDriver {
    std::wstring name;                         ///< adapter description
    std::vector<VideoDevice> devices;
    std::vector<options::VideoMode> modes;
};

/// @brief Enumerate all adapters with devices and display modes. Never empty.
/// @note Faithful stand-in for Options' Callback/sub_403A40/sub_4040C0. Uses
///       EnumDisplayDevices/EnumDisplaySettings (DirectDraw is the port's replace-target).
std::vector<VideoDriver> enumerateVideo();

}  // namespace options::win32
