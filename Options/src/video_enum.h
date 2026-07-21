// video_enum.h — real DirectDraw7 / Direct3D7 device enumeration
// Faithful reimplementation of Options.exe's Callback/sub_403A40/sub_4040C0:
// enumerate DirectDraw drivers -> per driver enumerate display modes and D3D devices.
#pragma once

#include <string>
#include <vector>

struct VideoMode { int w, h, bpp, freq; };

struct VideoDevice {
    std::wstring name;     // "Direct3D HAL", "Direct3D T&L HAL", "RGB Emulation"
    bool isHardware;       // HAL/TnL = true, RGB Emulation = false
};

struct VideoDriver {
    std::wstring name;                    // adapter description
    std::vector<VideoDevice> devices;
    std::vector<VideoMode>   modes;       // unique, sorted
};

// Enumerate all drivers with their devices and display modes.
// Never returns empty: falls back to EnumDisplaySettings for modes / a default driver.
std::vector<VideoDriver> EnumerateVideo();
