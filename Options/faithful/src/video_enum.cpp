// video_enum.cpp — real video enumeration WITHOUT DirectDraw.
//
// Why not DirectDraw7 here: creating an IDirectDraw7 on the real display driver
// (even briefly, for enumeration) grabs/alters the display and leaves GDI paint in a
// state that DEADLOCKS the first combo-dropdown paint on Win11 (reproduced; wine's
// emulation didn't hit it). SetCooperativeLevel only papered over it. Since the whole
// DirectDraw path is the replace-target of this port anyway, enumeration uses the safe
// modern WinAPI:
//   - adapters : EnumDisplayDevices   (real driver names)
//   - modes    : EnumDisplaySettings  (real resolutions / bpp / refresh)
//   - devices  : the standard Direct3D device set (HAL + RGB Emulation)
// The original enumerated D3D devices via IDirect3D7::EnumDevices; that exact list is
// deferred until the renderer is rebuilt (old DirectDraw code is in git history).
#include "video_enum.h"

#include <windows.h>

#include <algorithm>

static void collectModes(const wchar_t* device, std::vector<VideoMode>& out) {
    DEVMODEW dm; ZeroMemory(&dm, sizeof(dm)); dm.dmSize = sizeof(dm);
    for (int n = 0; EnumDisplaySettingsW(device, n, &dm); ++n)
        out.push_back({(int)dm.dmPelsWidth, (int)dm.dmPelsHeight,
                       (int)dm.dmBitsPerPel, (int)dm.dmDisplayFrequency});
}

static void dedupeSortModes(std::vector<VideoMode>& m) {
    std::sort(m.begin(), m.end(), [](const VideoMode& a, const VideoMode& b) {
        if (a.w != b.w) return a.w < b.w;
        if (a.h != b.h) return a.h < b.h;
        if (a.bpp != b.bpp) return a.bpp < b.bpp;
        return a.freq < b.freq;
    });
    m.erase(std::unique(m.begin(), m.end(), [](const VideoMode& a, const VideoMode& b) {
        return a.w == b.w && a.h == b.h && a.bpp == b.bpp && a.freq == b.freq;
    }), m.end());
}

std::vector<VideoDriver> EnumerateVideo() {
    std::vector<VideoDriver> drivers;

    DISPLAY_DEVICEW dd; ZeroMemory(&dd, sizeof(dd)); dd.cb = sizeof(dd);
    for (DWORD i = 0; EnumDisplayDevicesW(nullptr, i, &dd, 0); ++i) {
        if (dd.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) {
            VideoDriver drv;
            drv.name = dd.DeviceString[0] ? dd.DeviceString : dd.DeviceName;
            collectModes(dd.DeviceName, drv.modes);
            drv.devices.push_back({L"Direct3D HAL", true});
            drv.devices.push_back({L"RGB Emulation", false});
            drivers.push_back(std::move(drv));
        }
        ZeroMemory(&dd, sizeof(dd)); dd.cb = sizeof(dd);
    }

    if (drivers.empty()) {                          // fallback: primary display
        VideoDriver drv;
        drv.name = L"Основной видеодрайвер";
        collectModes(nullptr, drv.modes);
        drv.devices.push_back({L"Direct3D HAL", true});
        drivers.push_back(std::move(drv));
    }

    for (auto& drv : drivers) dedupeSortModes(drv.modes);
    return drivers;
}
